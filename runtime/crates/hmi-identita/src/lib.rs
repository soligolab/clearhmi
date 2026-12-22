//! Identity of an **installation**: who may open the IDE, independently of any project.
//!
//! # Perché questo crate esiste, e perché non è `hmi-auth`
//!
//! `hmi-auth` tiene gli utenti **del progetto**: vivono in `users.yaml` dentro la cartella del
//! progetto, viaggiano con il deploy e proteggono l'impianto. Sono gli operatori di reparto.
//!
//! Qui stanno gli utenti **dell'installazione**: chi apre l'editor. Sono due cose diverse e
//! mescolarle è già costato caro — il 14-09-2026 definire il primo utente di un progetto
//! (un Operator, pensato per il pannello) ha chiuso il maintainer fuori dal proprio editor,
//! perché scrivere `users.yaml` accendeva l'autenticazione **nello stesso runtime** che serviva
//! l'IDE. La correzione di allora spense l'autenticazione sull'IDE del tutto, con un prezzo
//! dichiarato: «un IDE raggiungibile in rete non ha più password» (Q56). Questo crate è il modo
//! di pagare quel debito senza rifare la confusione: due archivi, due scopi.
//!
//! Lo dice anche la decisione 22 del piano identità: account cloud e account d'impianto separati.
//!
//! # Scelte, con il loro motivo
//!
//! - **SQLite e non YAML.** Gli utenti del progetto sono pochi e si leggono tutti insieme; qui
//!   servono ricerche per email, conteggi per le quote (decisione 23) e — soprattutto — scritture
//!   da **più processi**: il gateway e i container dei progetti condividono lo stesso archivio.
//!   Un file YAML riscritto per intero da due processi si perde pezzi. `rusqlite` è già una
//!   dipendenza del workspace (lo usa lo storico), quindi non se ne aggiungono.
//! - **Le sessioni sono persistite**, al contrario di `hmi-auth` che le tiene in RAM. Dietro un
//!   gateway che avvia e ferma container, una sessione che muore al riavvio del processo
//!   significa buttare fuori l'utente ogni volta che la piattaforma si muove.
//! - **Il token non è salvato in chiaro**: nel database va il suo SHA-256. Se il file finisce
//!   nelle mani sbagliate — una copia di sicurezza, un disco dismesso — non contiene sessioni
//!   utilizzabili. È la stessa ragione per cui le password non si salvano in chiaro, applicata a
//!   una credenziale che vale quanto una password finché non scade.
//! - **L'identità è l'email** (decisione 19): serve per la verifica dell'indirizzo, il recupero
//!   password e gli inviti, che arrivano in Fase 5.
//! - **Il limite ai tentativi resta in memoria.** È per sua natura effimero: un riavvio azzera il
//!   blocco, come in `hmi-auth`. Persisterlo darebbe a chi prova password un modo di bloccare un
//!   utente vero in modo duraturo.
//!
//! # Fuori perimetro, per ora
//!
//! Aziende, appartenenze e quote (Fase 3), TOTP e verifica dell'indirizzo (Fase 5). Lo schema
//! lascia il posto a `totp_segreto` perché aggiungere una colonna a una tabella già popolata è
//! più scomodo che prevederla, ma qui nessuno la legge.

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::task;
use tracing::{info, warn};

/// Ruolo di un utente dell'installazione.
///
/// Ordinato dal più debole al più forte, così `>=` confronta correttamente — stessa convenzione
/// di `hmi_auth::Role`, e per la stessa ragione: i controlli di permesso si scrivono una volta.
///
/// Sono **due** e non quattro perché la decisione 18 ne prevede due per l'azienda
/// (amministratore e sviluppatore). Il terzo, l'amministratore di piattaforma che approva le
/// aziende (decisione 17), arriva con le aziende stesse in Fase 3: aggiungerlo ora vorrebbe dire
/// inventare adesso cosa può fare, e si deciderebbe per inerzia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Ruolo {
    Sviluppatore,
    Amministratore,
}

impl Ruolo {
    pub fn come_testo(self) -> &'static str {
        match self {
            Ruolo::Sviluppatore => "sviluppatore",
            Ruolo::Amministratore => "amministratore",
        }
    }

    fn da_testo(s: &str) -> anyhow::Result<Self> {
        match s {
            "sviluppatore" => Ok(Ruolo::Sviluppatore),
            "amministratore" => Ok(Ruolo::Amministratore),
            altro => Err(anyhow::anyhow!("ruolo sconosciuto nel database: {altro}")),
        }
    }
}

/// Stato di un'azienda nel suo percorso di approvazione (decisione 17): chi si
/// registra prova l'editor con quote piccole, e i pannelli si abbinano solo ad
/// azienda approvata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatoAzienda {
    InProva,
    Approvata,
    Sospesa,
}

impl StatoAzienda {
    pub fn come_testo(self) -> &'static str {
        match self {
            StatoAzienda::InProva => "in_prova",
            StatoAzienda::Approvata => "approvata",
            StatoAzienda::Sospesa => "sospesa",
        }
    }
    fn da_testo(s: &str) -> Self {
        match s {
            "approvata" => StatoAzienda::Approvata,
            "sospesa" => StatoAzienda::Sospesa,
            // Nel dubbio la meno potente: uno stato illeggibile non deve
            // promuovere un'azienda ad approvata.
            _ => StatoAzienda::InProva,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Azienda {
    pub id: i64,
    pub nome: String,
    pub stato: StatoAzienda,
    pub marchio: Option<String>,
    /// Predefinita per i progetti **nuovi**, e tetto massimo — non la versione
    /// con cui si apre un progetto, che e del progetto (decisione 44). Vedi il
    /// commento nello schema: **non ha ancora effetto**.
    pub versione_predefinita: Option<String>,
    pub implicita: bool,
    /// La cartella sotto la radice dei progetti. Vuota = la radice stessa,
    /// che e il caso dell'azienda implicita.
    pub cartella: String,
    /// Quanti progetti l'azienda puo tenere **aperti insieme**: ogni
    /// progetto aperto e un container da avviare (maintainer, 08-10-2026).
    /// Non il numero totale di progetti, che non e una quota.
    pub max_progetti_aperti: Option<i64>,
    /// Quanti progetti in tutto (28-10-2026). Diverso da
    /// `max_progetti_aperti`, che conta i container accesi insieme.
    pub max_progetti_totali: Option<i64>,
    pub max_pannelli: Option<i64>,
    pub max_byte: Option<i64>,
    /// **L'azienda di una persona sola**, nata con lei alla registrazione.
    /// Serve alla console a distinguere un curioso da un cliente.
    pub personale: bool,
    pub creata_ms: u64,
    /// **La posta dell'azienda** (schema 7, 10-11-2026). I progetti
    /// dell'azienda nel cloud che non hanno un SMTP proprio usano questo; se
    /// manca, quello dell'installazione. La catena e progetto → azienda →
    /// installazione (piano 2026-10-26-aprire-sws-soligo-net, punto 4).
    /// `None` su `smtp_host` = l'azienda non ha una posta sua.
    pub smtp_host: Option<String>,
    pub smtp_porta: Option<i64>,
    pub smtp_da: Option<String>,
    pub smtp_utente: Option<String>,
    /// La password non esce MAI nel JSON: la console la rilegge solo come
    /// `smtp_password_impostata`, e chi la deve usare (il gateway) la prende
    /// dalla struct. `Azienda` deriva solo `Serialize`, quindi saltarla in
    /// serializzazione basta.
    #[serde(skip_serializing)]
    pub smtp_password: Option<String>,
    /// Derivato, non una colonna: c'e una password non vuota.
    pub smtp_password_impostata: bool,
    pub smtp_starttls: Option<bool>,
}

/// What [`Identita::reject_sign_up`] removed. The caller removes the folder.
#[derive(Debug, Clone, PartialEq)]
pub struct RejectedSignUp {
    pub name: String,
    pub folder: String,
    pub emails: Vec<String>,
}

/// Distingue «campo assente» da «campo a `null`».
///
/// Serve perche serde, per un `Option<Option<T>>`, legge `null` come `None` —
/// cioe come se il campo non ci fosse — e cosi la differenza fra «non
/// toccare» e «metti a vuoto» sparisce proprio dove conta: una PATCH che
/// manda solo lo stato non deve cancellare il marchio, e una che manda
/// `marchio: null` deve cancellarlo.
fn doppia_opzione<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Deserialize::deserialize(d).map(Some)
}

/// Quello che si puo cambiare di un'azienda dalla console.
///
/// Campo **assente** = non toccare. Campo a **`null`** = metti a vuoto. Due
/// cose diverse, e per tenerle diverse serve `doppia_opzione` qui sopra.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModificaAzienda {
    #[serde(default)]
    pub nome: Option<String>,
    #[serde(default)]
    pub stato: Option<StatoAzienda>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub marchio: Option<Option<String>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub versione_predefinita: Option<Option<String>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub max_progetti_aperti: Option<Option<i64>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub max_progetti_totali: Option<Option<i64>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub max_pannelli: Option<Option<i64>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub max_byte: Option<Option<i64>>,
    // La posta dell'azienda (schema 7, 10-11-2026). Stessa regola degli altri:
    // assente = non toccare, `null` = svuota.
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub smtp_host: Option<Option<String>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub smtp_porta: Option<Option<i64>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub smtp_da: Option<Option<String>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub smtp_utente: Option<Option<String>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub smtp_password: Option<Option<String>>,
    #[serde(default, deserialize_with = "doppia_opzione")]
    pub smtp_starttls: Option<Option<bool>>,
}

/// Un utente, senza la sua password. Il tipo pubblico non porta l'hash: così non può finire in
/// una risposta HTTP per distrazione.
#[derive(Debug, Clone, Serialize)]
pub struct Utente {
    pub id: i64,
    pub email: String,
    pub nome: String,
    pub ruolo: Ruolo,
    pub attivo: bool,
    pub deve_cambiare_password: bool,
    /// Chi approva le aziende (decisione 17). **Asse diverso** dal ruolo in
    /// azienda, non un grado piu alto: un amministratore d'azienda non deve
    /// poter approvare se stesso.
    pub amministratore_piattaforma: bool,
    pub creato_ms: u64,
}

/// Esito di un accesso riuscito.
#[derive(Debug, Clone, Serialize)]
pub struct Accesso {
    pub token: String,
    pub utente: Utente,
    pub scade_ms: u64,
}

/// Perché un accesso è stato rifiutato.
///
/// `Bloccato` è distinto da `CredenzialiErrate` perché il chiamante deve rispondere 429 con
/// `Retry-After` e non 401: un client che riprova a oltranza contro un 401 peggiora il blocco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rifiuto {
    CredenzialiErrate,
    Bloccato {
        riprova_fra: Duration,
    },
    UtenteDisattivato,
    /// Si e registrato da solo e non ha ancora confermato l'indirizzo
    /// (30-10-2026, ramo C di `docs/archive/2026-10-26-aprire-sws-soligo-net.md`).
    /// Distinto da `UtenteDisattivato` perche la risposta e diversa: «guarda
    /// la posta», non «chiedi all'amministratore». Si dice solo **dopo** una
    /// password giusta, quindi non rivela chi e iscritto.
    DaConfermare,
    /// The password (or PIN) is right, and the second factor is next
    /// (`two_factor.rs`): no session yet, a challenge that the code turns
    /// into one — or, with 2FA required and not set up, that lets the person
    /// set it up.
    SecondFactor {
        challenge: String,
        kind: two_factor::ChallengeKind,
    },
}

impl std::fmt::Display for Rifiuto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rifiuto::CredenzialiErrate => write!(f, "credenziali errate"),
            Rifiuto::Bloccato { riprova_fra } => {
                write!(
                    f,
                    "troppi tentativi, riprova fra {}s",
                    riprova_fra.as_secs()
                )
            }
            Rifiuto::UtenteDisattivato => write!(f, "utente disattivato"),
            Rifiuto::DaConfermare => write!(f, "indirizzo non ancora confermato"),
            Rifiuto::SecondFactor { .. } => write!(f, "second factor required"),
        }
    }
}

/// Quante volte si può sbagliare, e per quanto si resta fuori.
const TENTATIVI_MAX: u32 = 5;
const FINESTRA: Duration = Duration::from_secs(300);
/// Durata di una sessione. Scorre a ogni uso (vedi [`Identita::valida`]).
const DURATA_SESSIONE: Duration = Duration::from_secs(8 * 3600);
/// «Ricordami su questo browser»: 30 giorni, anche questi scorrevoli. La
/// durata sta nella riga della sessione (schema 5), non in una costante sola.
pub const DURATA_RICORDAMI: Duration = Duration::from_secs(30 * 24 * 3600);

#[derive(Debug, Clone, Copy)]
struct Fallimenti {
    inizio: Instant,
    quanti: u32,
    bloccato_fino: Option<Instant>,
}

/// L'archivio delle identità dell'installazione.
///
/// Si clona a buon mercato (`Arc` dentro) e si condivide fra i gestori delle rotte.
#[derive(Clone)]
pub struct Identita {
    conn: Arc<Mutex<Connection>>,
    /// Effimero di proposito: vedi la nota in testa al modulo.
    fallimenti: Arc<Mutex<HashMap<String, Fallimenti>>>,
    /// I codici monouso in volo (verifica della registrazione, PIN). In
    /// memoria come i fallimenti: un riavvio invalida i codici di una finestra
    /// di dieci minuti, ed e un prezzo che vale una tabella in meno.
    codici: Arc<Mutex<HashMap<(String, registrazione::Scopo), registrazione::InVolo>>>,
    /// The second-factor challenges in flight (`two_factor.rs`): in memory,
    /// five minutes each, like the codes above.
    sfide: Arc<Mutex<HashMap<String, two_factor::Challenge>>>,
    /// Who proved their mail box with a PIN, and when (22-11-2026): for ten
    /// minutes after it, changing their own password doesn't ask for the
    /// current one, which a new user may never have known. In memory: a
    /// restart only brings the question back.
    pin_proofs: Arc<Mutex<HashMap<i64, std::time::Instant>>>,
    percorso: PathBuf,
}

/// How long a PIN login stands in for the current password.
pub const PIN_PROOF_TTL: Duration = Duration::from_secs(10 * 60);

mod ai_keys;
pub mod two_factor;
pub use ai_keys::{AiKeyInfo, AI_PREFERENCE_KINDS, MASTER_KEY_FILE};
mod ide_prefs;
pub use ide_prefs::IDE_PREFS_MAX_BYTES;
pub use two_factor::{ChallengeKind, TwoFactorSetup, TwoFactorStatus};
mod registrazione;
pub use registrazione::{Registrato, Scopo, VERSIONE_CONDIZIONI};
mod ciclo_di_vita;
pub mod trash;
pub use ciclo_di_vita::{Cancellato, DaAvvisare, Motivo, INATTIVITA, PREAVVISO};
pub use trash::{TrashRefusal, Trashed, TrashedCompany};

fn ora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// L'impronta di un token. Nel database non finisce mai il token in chiaro.
fn impronta(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    format!("{:x}", h.finalize())
}

pub fn cifra_password(password: &str) -> anyhow::Result<String> {
    let sale = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &sale)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("hash password: {e}"))
}

/// Un hash malformato vale «non combacia», non un errore: un record corrotto non deve far
/// passare nessuno, ma nemmeno rompere l'accesso di tutti gli altri.
pub fn verifica_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(h) => Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok(),
        Err(_) => false,
    }
}

/// C'e gia la colonna che questo `ALTER TABLE` aggiungerebbe?
///
/// SQLite non ha `ADD COLUMN IF NOT EXISTS`, e tentare e ignorare l'errore
/// nasconderebbe anche gli errori veri. Si guarda invece l'elenco delle
/// colonne, che e una domanda diretta con una risposta chiara.
fn colonna_presente(conn: &Connection, tabella: &str, sql_alter: &str) -> bool {
    let Some(nome) = sql_alter
        .split("ADD COLUMN ")
        .nth(1)
        .and_then(|r| r.split(' ').next())
    else {
        return true; // non so cosa aggiungere: meglio non provarci
    };
    ha_colonna(conn, tabella, nome)
}

/// La domanda semplice: **questa tabella ha questa colonna?**
///
/// Separata da [`colonna_presente`], che prende un'istruzione `ADD COLUMN` e
/// ne estrae il nome. Erano la stessa funzione, e il 09-10-2026 ci ho
/// sbattuto: chiamandola con un nome di colonna nudo, lo `split("ADD COLUMN ")`
/// non trova niente e la funzione risponde `true` — «c'e gia», che per un
/// `ADD COLUMN` e la risposta prudente e per una domanda diretta e una
/// bugia. La migrazione che dipendeva da quella risposta non e mai partita,
/// in silenzio.
///
/// In caso di dubbio risponde `true`, come prima: chi la usa decide di **non**
/// agire, e non agire su un'incertezza e piu sicuro che agire.
fn ha_colonna(conn: &Connection, tabella: &str, nome: &str) -> bool {
    let mut q = match conn.prepare(&format!("PRAGMA table_info({tabella})")) {
        Ok(q) => q,
        Err(_) => return true,
    };
    q.query_map([], |r| r.get::<_, String>(1))
        .map(|righe| righe.flatten().any(|c| c == nome))
        .unwrap_or(true)
}

/// Lo schema. `user_version` di SQLite fa da numero di revisione: una migrazione futura guarda
/// quello e sa da dove partire, senza doverlo indovinare dalle tabelle presenti.
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS utenti (
    id                     INTEGER PRIMARY KEY AUTOINCREMENT,
    email                  TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    nome                   TEXT    NOT NULL DEFAULT '',
    hash_password          TEXT    NOT NULL,
    ruolo                  TEXT    NOT NULL,
    attivo                 INTEGER NOT NULL DEFAULT 1,
    deve_cambiare_password INTEGER NOT NULL DEFAULT 0,
    totp_segreto           TEXT,
    totp_attivo            INTEGER NOT NULL DEFAULT 0,
    creato_ms              INTEGER NOT NULL,
    aggiornato_ms          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessioni (
    impronta_token TEXT    PRIMARY KEY,
    utente_id      INTEGER NOT NULL REFERENCES utenti(id) ON DELETE CASCADE,
    creata_ms      INTEGER NOT NULL,
    scade_ms       INTEGER NOT NULL,
    ultimo_uso_ms  INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sessioni_utente ON sessioni(utente_id);

-- ── Aziende (schema 2, 06-10-2026) ──────────────────────────────────────────
--
-- Le aziende esistono SEMPRE, anche su un'installazione singola, che ne ha una
-- sola e `implicita = 1` e non la mostra mai. Una forma sola di sistema invece
-- di due: e il vincolo della decisione 27 — il cloud e un modo di far girare
-- l'IDE, non un prodotto diverso — e significa un percorso solo da provare.
CREATE TABLE IF NOT EXISTS aziende (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    nome             TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    stato            TEXT    NOT NULL DEFAULT 'in_prova',
    -- Id di un marchio del catalogo (decisione 43). NULL = quello predefinito.
    marchio          TEXT,
    -- Versione dell'immagine PREDEFINITA per i progetti nuovi di questa
    -- azienda, e tetto massimo. NON e la versione con cui si apre un progetto:
    -- quella e del PROGETTO (decisione 44, 06-10-2026).
    --
    -- Perche: un'azienda con decine di pannelli non li ha tutti aggiornati, e
    -- l'unita che si deploya su un parco di pannelli e il progetto, non
    -- l'azienda. Il dato per progetto esiste gia e non va inventato: e
    -- `saved_by` in project.yaml, che `stamp_and_serialize` scrive a ogni
    -- salvataggio (hmi-core/src/project.rs:1956) e su cui `needs_update()` si
    -- basa gia oggi.
    --
    -- NON HA ANCORA EFFETTO: nessuno avvia container per versione finche non
    -- c'e il gateway (Fase 4). E qui perche aggiungere una colonna a una
    -- tabella popolata e piu scomodo che prevederla — ma un campo inerte che
    -- sembra funzionare e peggio di uno assente, quindi la console DEVE dirlo
    -- a schermo.
    versione_predefinita TEXT,
    implicita        INTEGER NOT NULL DEFAULT 0,
    -- La cartella sotto la radice dei progetti. Fissata alla creazione e MAI
    -- cambiata dopo: rinominare un'azienda non deve spostare le cartelle dei
    -- suoi progetti, che e un'operazione su dati veri con un modo di fallire
    -- a meta.
    --
    -- Per l'azienda IMPLICITA e la stringa vuota, cioe la radice stessa.
    -- Cosi su un'installazione che esisteva gia nessun progetto si sposta:
    -- i suoi restano dove sono, e le aziende nuove nascono in sottocartelle
    -- accanto a loro. Una migrazione che non muove dati e una migrazione che
    -- non puo perderli.
    cartella         TEXT    NOT NULL DEFAULT '',
    -- **Un'azienda a testa** (schema 4, 28-10-2026). Chi si registra da solo
    -- su un'istanza aperta nasce con un'azienda sua, di cui e Sviluppatore:
    -- cosi «vede solo i suoi progetti», «niente console» e «non invita
    -- nessuno» sono conseguenze di regole che esistono gia, invece di tre
    -- concetti nuovi. Vedi docs/archive/2026-10-26-aprire-sws-soligo-net.md.
    --
    -- NON si riusa `implicita`: quella e l'azienda singola condivisa di
    -- un'installazione locale, e il codice la confronta in piu punti. Questa
    -- serve alla console, per non confondere venti curiosi con venti clienti.
    personale        INTEGER NOT NULL DEFAULT 0,
    -- Quote (decisione 23). Anche queste senza effetto in 3a: le colonne ci
    -- sono, il conteggio arriva con la 3b.
    max_progetti_aperti INTEGER,
    -- Quanti progetti in tutto, non quanti aperti insieme (28-10-2026).
    -- `max_progetti_aperti` e un tetto sui container accesi; questo e un tetto
    -- su quanta roba si puo tenere. Stessa semantica delle altre: NULL non
    -- limita, 0 non concede.
    max_progetti_totali INTEGER,
    max_pannelli     INTEGER,
    max_byte         INTEGER,
    -- La posta dell'azienda (schema 7, 10-11-2026): i progetti dell'azienda
    -- nel cloud senza un SMTP proprio usano questa, e senza questa quella
    -- dell'installazione (catena progetto → azienda → installazione, piano
    -- 2026-10-26-aprire-sws-soligo-net, punto 4). Tutte nullable: smtp_host
    -- NULL vuol dire «nessuna posta sua». PIN e registrazione restano sulla
    -- posta dell'installazione.
    smtp_host        TEXT,
    smtp_porta       INTEGER,
    smtp_da          TEXT,
    smtp_utente      TEXT,
    smtp_password    TEXT,
    smtp_starttls    INTEGER,
    creata_ms        INTEGER NOT NULL,
    aggiornata_ms    INTEGER NOT NULL
);

-- Chi sta in quale azienda, e con che ruolo (decisione 18).
CREATE TABLE IF NOT EXISTS membri (
    azienda_id INTEGER NOT NULL REFERENCES aziende(id) ON DELETE CASCADE,
    utente_id  INTEGER NOT NULL REFERENCES utenti(id)  ON DELETE CASCADE,
    ruolo      TEXT    NOT NULL,
    PRIMARY KEY (azienda_id, utente_id)
);

CREATE INDEX IF NOT EXISTS idx_membri_utente ON membri(utente_id);

-- The user's AI provider keys (schema 8, 15-11-2026), encrypted: the value is
-- in `ciphertext` (AES-256-GCM), never in the clear; the master key is a file of
-- its own (`ai_keys.rs`). It goes with the user.
CREATE TABLE IF NOT EXISTS ai_keys (
    user_id     INTEGER NOT NULL REFERENCES utenti(id) ON DELETE CASCADE,
    provider    TEXT    NOT NULL,
    nonce       BLOB    NOT NULL,
    ciphertext  BLOB    NOT NULL,
    last4       TEXT    NOT NULL,
    created_ms  INTEGER NOT NULL,
    PRIMARY KEY (user_id, provider)
);

-- The sign-ups the administrator was already reminded of (07-12-2026).
CREATE TABLE IF NOT EXISTS approval_reminders (
    company_id INTEGER PRIMARY KEY REFERENCES aziende(id) ON DELETE CASCADE,
    sent_ms    INTEGER NOT NULL
);

-- The model a user prefers for each AI provider (16-11-2026). Apart from the
-- keys: a new key does not forget the model, and the model is no secret.
CREATE TABLE IF NOT EXISTS ai_models (
    user_id     INTEGER NOT NULL REFERENCES utenti(id) ON DELETE CASCADE,
    provider    TEXT    NOT NULL,
    model       TEXT    NOT NULL,
    PRIMARY KEY (user_id, provider)
);

-- The provider a user prefers, one for text and one for images (17-11-2026).
-- It counts only where the project chose none; which names are valid is
-- decided by the web layer, that knows the AI menu.
CREATE TABLE IF NOT EXISTS ai_preferences (
    user_id     INTEGER NOT NULL REFERENCES utenti(id) ON DELETE CASCADE,
    kind        TEXT    NOT NULL CHECK (kind IN ('text', 'images')),
    provider    TEXT    NOT NULL,
    PRIMARY KEY (user_id, kind)
);

-- The IDE preferences of a user (04-12-2026): one JSON object, whose keys
-- only the IDE reads. Before, they were in the browser's localStorage.
CREATE TABLE IF NOT EXISTS ide_preferences (
    user_id     INTEGER PRIMARY KEY REFERENCES utenti(id) ON DELETE CASCADE,
    json        TEXT    NOT NULL,
    updated_ms  INTEGER NOT NULL
);
"#;

/// `amministratore_piattaforma` arriva con lo schema 2 su una tabella che puo
/// gia esistere, quindi va aggiunta a parte: `CREATE TABLE IF NOT EXISTS` non
/// tocca una tabella presente.
///
/// E un asse **diverso** dal ruolo in azienda, non un grado piu alto: chi
/// approva le aziende (decisione 17) fa un altro mestiere rispetto a chi
/// amministra la propria. Un amministratore d'azienda non deve poter approvare
/// se stesso.
const COLONNE_V2: &[(&str, &str)] = &[
    (
        "aziende",
        "ALTER TABLE aziende ADD COLUMN cartella TEXT NOT NULL DEFAULT ''",
    ),
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN amministratore_piattaforma INTEGER NOT NULL DEFAULT 0",
    ),
];

/// Schema 4 (28-10-2026): l'azienda personale e il tetto sui progetti in tutto.
///
/// Stessa forma di `COLONNE_V2` e stessa ragione: `CREATE TABLE IF NOT EXISTS`
/// non tocca una tabella che c'e' gia', quindi le colonne nuove vanno aggiunte
/// a parte. Tutte e due hanno un default che lascia gli archivi esistenti
/// esattamente come sono — `personale = 0` (nessuna delle aziende di oggi lo
/// e') e `max_progetti_totali = NULL` (nessun limite).
const COLONNE_V4: &[(&str, &str)] = &[
    (
        "aziende",
        "ALTER TABLE aziende ADD COLUMN personale INTEGER NOT NULL DEFAULT 0",
    ),
    (
        "aziende",
        "ALTER TABLE aziende ADD COLUMN max_progetti_totali INTEGER",
    ),
];

/// Schema 5 (30-10-2026): registrazione da sé, «ricordami», ultimo accesso.
///
/// - `sessioni.durata_ms`: NULL = le 8 ore di [`DURATA_SESSIONE`]. Il rinnovo
///   scorrevole usa il valore della riga, cosi «ricordami» resta 30 giorni a
///   ogni uso invece di ricadere a 8 ore alla prima richiesta.
/// - `utenti.da_confermare`: chi si e registrato e non ha ancora scritto il
///   codice ricevuto per posta. Sta con `attivo = 0`, quindi ogni regola che
///   gia guarda `attivo` lo tiene fuori senza saperne niente.
/// - `utenti.condizioni_versione` / `condizioni_ms`: quali condizioni ha
///   accettato e quando — lo chiede l'informativa (`docs/legale/LEGGIMI.md`).
/// - `utenti.ultimo_accesso_ms`: la base dell'avviso di inattivita a 12 mesi.
const COLONNE_V5: &[(&str, &str)] = &[
    (
        "sessioni",
        "ALTER TABLE sessioni ADD COLUMN durata_ms INTEGER",
    ),
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN da_confermare INTEGER NOT NULL DEFAULT 0",
    ),
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN condizioni_versione TEXT",
    ),
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN condizioni_ms INTEGER",
    ),
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN ultimo_accesso_ms INTEGER",
    ),
];

/// Schema 6 (30-10-2026): il ciclo di vita degli account che si registrano da
/// sé (decisioni del maintainer nel piano `2026-10-26-aprire-sws-soligo-net.md`).
///
/// - `utenti.da_se`: l'account è nato dalla registrazione aperta. L'avviso di
///   inattività e la cancellazione valgono **solo** per questi: gli utenti
///   creati da un amministratore d'azienda li gestisce l'azienda. Gli account
///   registrati prima di questa colonna si riconoscono dalle condizioni
///   accettate, che solo la registrazione scrive.
/// - `utenti.avviso_inattivita_ms`: quando è partito l'avviso dei 12 mesi. Un
///   accesso lo azzera; 30 giorni dopo, senza accessi, l'account si cancella.
/// - `utenti.chiuso_ms`: quando l'interessato ha chiuso l'account. Da subito è
///   disattivato; 30 giorni dopo si cancella, salvo una riattivazione dalla
///   console, che azzera questa colonna.
const COLONNE_V6: &[(&str, &str)] = &[
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN da_se INTEGER NOT NULL DEFAULT 0",
    ),
    (
        "utenti",
        "ALTER TABLE utenti ADD COLUMN avviso_inattivita_ms INTEGER",
    ),
    ("utenti", "ALTER TABLE utenti ADD COLUMN chiuso_ms INTEGER"),
];

/// Schema 7 (10-11-2026): la posta dell'azienda. Sei colonne nullable su
/// `aziende`, nessun dato si muove: un archivio esistente resta com'era e
/// ogni azienda continua a usare la posta dell'installazione finche
/// l'amministratore d'azienda non ne imposta una sua.
const COLONNE_V7: &[(&str, &str)] = &[
    ("aziende", "ALTER TABLE aziende ADD COLUMN smtp_host TEXT"),
    (
        "aziende",
        "ALTER TABLE aziende ADD COLUMN smtp_porta INTEGER",
    ),
    ("aziende", "ALTER TABLE aziende ADD COLUMN smtp_da TEXT"),
    ("aziende", "ALTER TABLE aziende ADD COLUMN smtp_utente TEXT"),
    (
        "aziende",
        "ALTER TABLE aziende ADD COLUMN smtp_password TEXT",
    ),
    (
        "aziende",
        "ALTER TABLE aziende ADD COLUMN smtp_starttls INTEGER",
    ),
];

impl Identita {
    /// Apre (o crea) l'archivio in `percorso`, di solito `<config_dir>/identita.db`.
    pub async fn apri(percorso: impl AsRef<Path>) -> anyhow::Result<Self> {
        let percorso = percorso.as_ref().to_path_buf();
        let p = percorso.clone();
        let conn = task::spawn_blocking(move || -> anyhow::Result<Connection> {
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let conn = Connection::open(&p)?;
            // WAL: il gateway e i container dei progetti leggono lo stesso file insieme, e senza
            // questo un lettore blocca uno scrittore.
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "foreign_keys", "ON")?;
            // The revision before this opening: the one-shot data migrations
            // below (schema 11) look at it.
            let prima: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            conn.execute_batch(SCHEMA)?;
            // Colonne aggiunte a tabelle che possono gia esistere. Un errore
            // qui vuol dire quasi sempre «c'e gia», e in quel caso si tira
            // dritto: non esiste un `ADD COLUMN IF NOT EXISTS` in SQLite.
            for (tabella, sql) in COLONNE_V2 {
                if !colonna_presente(&conn, tabella, sql) {
                    conn.execute(sql, [])?;
                }
            }
            // v3: `max_progetti` diventa `max_progetti_aperti`.
            //
            // Non e un ritocco di stile. La colonna nasce dalla decisione 23
            // come «numero di progetti» di un'azienda; l'08-10-2026 il
            // maintainer ha ridefinito le quote — «non e un problema il
            // numero di utenti ma lo spazio, il numero di progetti
            // contemporanei aperti (quindi il numero di container da avviare)»
            // — e l'interfaccia della Fase 3c ci e stata costruita sopra con
            // il significato nuovo. Il nome diceva una cosa e il contenuto
            // un'altra: e la stessa forma del guasto che ha prodotto la regola
            // «un ramo alla volta», dove il conflitto non era nei file ma nel
            // significato, e nessuno strumento lo vedeva.
            if ha_colonna(&conn, "aziende", "max_progetti")
                && !ha_colonna(&conn, "aziende", "max_progetti_aperti")
            {
                conn.execute(
                    "ALTER TABLE aziende RENAME COLUMN max_progetti TO max_progetti_aperti",
                    [],
                )?;
            }
            for (tabella, sql) in COLONNE_V4 {
                if !colonna_presente(&conn, tabella, sql) {
                    conn.execute(sql, [])?;
                }
            }
            for (tabella, sql) in COLONNE_V5 {
                if !colonna_presente(&conn, tabella, sql) {
                    conn.execute(sql, [])?;
                }
            }
            for (tabella, sql) in COLONNE_V6 {
                if !colonna_presente(&conn, tabella, sql) {
                    conn.execute(sql, [])?;
                    if sql.contains(" da_se ") {
                        conn.execute(
                            "UPDATE utenti SET da_se = 1 WHERE condizioni_versione IS NOT NULL",
                            [],
                        )?;
                    }
                }
            }
            for (tabella, sql) in COLONNE_V7 {
                if !colonna_presente(&conn, tabella, sql) {
                    conn.execute(sql, [])?;
                }
            }
            // Schema 9 (22-11-2026): two-factor authentication.
            conn.execute_batch(two_factor::TABLES_V9)?;
            for (tabella, sql) in two_factor::COLUMNS_V9 {
                if !colonna_presente(&conn, tabella, sql) {
                    conn.execute(sql, [])?;
                }
            }
            // Schema 10 (11-12-2026): the trash of companies and users.
            conn.execute_batch(trash::TABLES_V10)?;
            // Schema 11 (18-12-2026): the 1 GB of the Free profile becomes a
            // real quota, also for the sign-up workspaces created before it
            // (default the maintainer accepted). Once only: a «no limit» set
            // later from the console stays. Companies made by hand keep their
            // value, NULL included.
            if prima < 11 {
                conn.execute(
                    "UPDATE aziende SET max_byte = ?1 WHERE personale = 1 AND max_byte IS NULL",
                    params![registrazione::PERSONAL_SPACE_BYTES],
                )?;
            }
            conn.pragma_update(None, "user_version", 11)?;
            // Il file contiene hash di password e sessioni: non deve essere leggibile da altri.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
            }
            Ok(conn)
        })
        .await??;
        info!(percorso = %percorso.display(), "archivio identità aperto");
        let id = Self {
            conn: Arc::new(Mutex::new(conn)),
            fallimenti: Arc::new(Mutex::new(HashMap::new())),
            codici: Arc::new(Mutex::new(HashMap::new())),
            sfide: Arc::new(Mutex::new(HashMap::new())),
            pin_proofs: Arc::new(Mutex::new(HashMap::new())),
            percorso,
        };
        id.assicura_azienda_implicita().await?;
        id.assicura_cartelle_aziende().await?;
        id.assicura_amministratore_piattaforma().await?;
        Ok(id)
    }

    pub fn percorso(&self) -> &Path {
        &self.percorso
    }

    /// Vero se esiste almeno un utente. È la domanda su cui si decide se mostrare la schermata
    /// del **primo accesso** invece di quella di login.
    pub async fn ha_utenti(&self) -> anyhow::Result<bool> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<bool> {
            let c = conn.lock().unwrap();
            let n: i64 = c.query_row("SELECT COUNT(*) FROM utenti", [], |r| r.get(0))?;
            Ok(n > 0)
        })
        .await?
    }

    pub async fn crea_utente(
        &self,
        email: &str,
        nome: &str,
        password: &str,
        ruolo: Ruolo,
        deve_cambiare_password: bool,
    ) -> anyhow::Result<Utente> {
        let email_pulita = email.trim().to_string();
        if email_pulita.is_empty() || !email_pulita.contains('@') {
            anyhow::bail!("email non valida: «{email}»");
        }
        if password.len() < 8 {
            anyhow::bail!("la password deve essere di almeno 8 caratteri");
        }
        let hash = cifra_password(password)?;
        let nome = nome.trim().to_string();
        let conn = self.conn.clone();
        let utente = task::spawn_blocking(move || -> anyhow::Result<Utente> {
            let c = conn.lock().unwrap();
            let adesso = ora_ms();
            // Il PRIMO utente di un'installazione e anche l'amministratore di
            // piattaforma: e chi ha appena dimostrato di avere accesso alla
            // macchina, e senza di lui non ci sarebbe nessuno a approvare le
            // aziende. Dal secondo in poi lo si assegna a mano dalla console.
            let primo: i64 = c
                .query_row("SELECT COUNT(*) FROM utenti", [], |r| r.get(0))
                .unwrap_or(1);
            let piattaforma = primo == 0;
            c.execute(
                "INSERT INTO utenti (email, nome, hash_password, ruolo, attivo,
                                     deve_cambiare_password, amministratore_piattaforma,
                                     creato_ms, aggiornato_ms)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?7)",
                params![
                    email_pulita,
                    nome,
                    hash,
                    ruolo.come_testo(),
                    deve_cambiare_password as i64,
                    piattaforma as i64,
                    adesso as i64
                ],
            )
            .map_err(|e| match e {
                rusqlite::Error::SqliteFailure(f, _)
                    if f.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    anyhow::anyhow!("esiste già un utente con l'indirizzo «{email_pulita}»")
                }
                altro => anyhow::anyhow!("creazione utente: {altro}"),
            })?;
            Ok(Utente {
                id: c.last_insert_rowid(),
                email: email_pulita,
                nome,
                ruolo,
                attivo: true,
                deve_cambiare_password,
                amministratore_piattaforma: piattaforma,
                creato_ms: adesso,
            })
        })
        .await??;
        info!(email = %utente.email, ruolo = utente.ruolo.come_testo(), "utente creato");
        Ok(utente)
    }

    /// Verifica le credenziali e apre una sessione di 8 ore.
    pub async fn accedi(&self, email: &str, password: &str) -> Result<Accesso, Rifiuto> {
        self.accedi_per(email, password, None).await
    }

    /// Verifica le credenziali e apre una sessione lunga `durata` (`None` = le
    /// 8 ore normali; «ricordami» passa [`DURATA_RICORDAMI`]).
    ///
    /// Il limite ai tentativi è **per email**, non per indirizzo IP: dietro un gateway tutti gli
    /// utenti condividono l'indirizzo, e bloccare quello chiuderebbe fuori anche gli innocenti.
    pub async fn accedi_per(
        &self,
        email: &str,
        password: &str,
        durata: Option<Duration>,
    ) -> Result<Accesso, Rifiuto> {
        let chiave = email.trim().to_lowercase();

        if let Some(attesa) = self.blocco_residuo(&chiave) {
            return Err(Rifiuto::Bloccato {
                riprova_fra: attesa,
            });
        }

        let conn = self.conn.clone();
        let chiave_sql = chiave.clone();
        let trovato = task::spawn_blocking(move || -> Option<(i64, String, bool, bool)> {
            let c = conn.lock().unwrap();
            c.query_row(
                "SELECT id, hash_password, attivo, da_confermare FROM utenti WHERE email = ?1",
                params![chiave_sql],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? != 0,
                        r.get::<_, i64>(3)? != 0,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()
        })
        .await
        .ok()
        .flatten();

        // Un utente inesistente e una password sbagliata danno la stessa risposta: dire «questo
        // indirizzo non esiste» regalerebbe a chi prova l'elenco degli iscritti.
        let Some((id, hash, attivo, da_confermare)) = trovato else {
            self.segna_fallimento(&chiave);
            return Err(Rifiuto::CredenzialiErrate);
        };
        if !verifica_password(password, &hash) {
            self.segna_fallimento(&chiave);
            return Err(Rifiuto::CredenzialiErrate);
        }
        if da_confermare {
            return Err(Rifiuto::DaConfermare);
        }
        if !attivo {
            return Err(Rifiuto::UtenteDisattivato);
        }

        self.fallimenti.lock().unwrap().remove(&chiave);
        self.complete_login(id, &chiave, durata).await
    }

    /// **L'unico posto che apre una sessione** (30-10-2026). Prima stava dentro
    /// `accedi`; ora lo chiamano la password, il PIN e la conferma della
    /// registrazione. Chi lo chiama ha gia verificato chi e la persona: qui si
    /// scrive la sessione e basta.
    pub(crate) async fn emetti_accesso(
        &self,
        id: i64,
        durata: Option<Duration>,
    ) -> anyhow::Result<Accesso> {
        let ruolo = self.ruolo_di(id).await.unwrap_or(Ruolo::Sviluppatore);
        let token = uuid::Uuid::new_v4().to_string();
        let durata_ms = durata.map(|d| d.as_millis() as i64);
        let scade_ms = ora_ms() + durata.unwrap_or(DURATA_SESSIONE).as_millis() as u64;
        let imp = impronta(&token);
        let conn = self.conn.clone();
        let utente = task::spawn_blocking(move || -> anyhow::Result<Utente> {
            let c = conn.lock().unwrap();
            let adesso = ora_ms();
            c.execute(
                "INSERT INTO sessioni
                   (impronta_token, utente_id, creata_ms, scade_ms, ultimo_uso_ms, durata_ms)
                 VALUES (?1, ?2, ?3, ?4, ?3, ?5)",
                params![imp, id, adesso as i64, scade_ms as i64, durata_ms],
            )?;
            // Un accesso azzera l'avviso d'inattività: chi è tornato non va cancellato.
            c.execute(
                "UPDATE utenti SET ultimo_accesso_ms = ?1, avviso_inattivita_ms = NULL WHERE id = ?2",
                params![adesso as i64, id],
            )?;
            // Pulizia opportunistica: le sessioni scadute non servono a nessuno e il momento in
            // cui se ne crea una è quello giusto per toglierle, senza un lavoro periodico in più.
            let _ = c.execute("DELETE FROM sessioni WHERE scade_ms < ?1", params![adesso as i64]);
            Ok(c.query_row(
                "SELECT id, email, nome, attivo, deve_cambiare_password,
                        amministratore_piattaforma, creato_ms
                 FROM utenti WHERE id = ?1",
                params![id],
                |r| {
                    Ok(Utente {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        nome: r.get(2)?,
                        ruolo,
                        attivo: r.get::<_, i64>(3)? != 0,
                        deve_cambiare_password: r.get::<_, i64>(4)? != 0,
                        amministratore_piattaforma: r.get::<_, i64>(5)? != 0,
                        creato_ms: r.get::<_, i64>(6)? as u64,
                    })
                },
            )?)
        })
        .await??;
        info!(email = %utente.email, "accesso riuscito");
        Ok(Accesso {
            token,
            utente,
            scade_ms,
        })
    }

    async fn ruolo_di(&self, id: i64) -> anyhow::Result<Ruolo> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Ruolo> {
            let c = conn.lock().unwrap();
            let s: String =
                c.query_row("SELECT ruolo FROM utenti WHERE id = ?1", params![id], |r| {
                    r.get(0)
                })?;
            Ruolo::da_testo(&s)
        })
        .await?
    }

    /// Valida un token e **fa scorrere** la scadenza.
    ///
    /// Lo scorrimento è deliberato: chi sta lavorando non deve essere buttato fuori a metà di una
    /// modifica solo perché sono passate otto ore dall'accesso. Chi ha smesso, invece, scade.
    pub async fn valida(&self, token: &str) -> Option<Utente> {
        self.valida_con_scadenza(token).await.map(|(u, _)| u)
    }

    /// Come [`Identita::valida`], e restituisce anche la scadenza nuova: la
    /// chiede `POST /api/auth/refresh`, che la rimanda al frontend perche
    /// rifissi il proprio timer di rinnovo.
    pub async fn valida_con_scadenza(&self, token: &str) -> Option<(Utente, u64)> {
        let imp = impronta(token);
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> Option<(Utente, u64)> {
            let c = conn.lock().unwrap();
            let adesso = ora_ms();
            let riga = c
                .query_row(
                    "SELECT u.id, u.email, u.nome, u.ruolo, u.attivo, u.deve_cambiare_password,
                            u.creato_ms, s.scade_ms, u.amministratore_piattaforma, s.durata_ms
                     FROM sessioni s JOIN utenti u ON u.id = s.utente_id
                     WHERE s.impronta_token = ?1",
                    params![imp],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, i64>(4)? != 0,
                            r.get::<_, i64>(5)? != 0,
                            r.get::<_, i64>(6)? as u64,
                            r.get::<_, i64>(7)? as u64,
                            r.get::<_, i64>(8)? != 0,
                            r.get::<_, Option<i64>>(9)?,
                        ))
                    },
                )
                .optional()
                .ok()
                .flatten()?;

            let (
                id,
                email,
                nome,
                ruolo,
                attivo,
                deve_cambiare,
                creato_ms,
                scade_ms,
                piattaforma,
                durata_ms,
            ) = riga;
            if scade_ms <= adesso {
                let _ = c.execute(
                    "DELETE FROM sessioni WHERE impronta_token = ?1",
                    params![imp],
                );
                return None;
            }
            // Un utente disattivato perde la sessione subito, senza aspettarne la scadenza:
            // altrimenti una revoca non arriverebbe a destinazione per ore.
            if !attivo {
                let _ = c.execute(
                    "DELETE FROM sessioni WHERE impronta_token = ?1",
                    params![imp],
                );
                return None;
            }
            // La durata e quella con cui la sessione e nata: una sessione
            // «ricordami» scorre di 30 giorni, le altre di 8 ore.
            let durata = durata_ms
                .filter(|d| *d > 0)
                .map(|d| d as u64)
                .unwrap_or(DURATA_SESSIONE.as_millis() as u64);
            let nuova_scadenza = adesso + durata;
            let _ = c.execute(
                "UPDATE sessioni SET ultimo_uso_ms = ?1, scade_ms = ?2 WHERE impronta_token = ?3",
                params![adesso as i64, nuova_scadenza as i64, imp],
            );
            Some((
                Utente {
                    id,
                    email,
                    nome,
                    ruolo: Ruolo::da_testo(&ruolo).unwrap_or(Ruolo::Sviluppatore),
                    attivo,
                    deve_cambiare_password: deve_cambiare,
                    amministratore_piattaforma: piattaforma,
                    creato_ms,
                },
                nuova_scadenza,
            ))
        })
        .await
        .ok()
        .flatten()
    }

    pub async fn esci(&self, token: &str) -> anyhow::Result<()> {
        let imp = impronta(token);
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            c.execute(
                "DELETE FROM sessioni WHERE impronta_token = ?1",
                params![imp],
            )?;
            Ok(())
        })
        .await?
    }

    pub async fn elenca(&self) -> anyhow::Result<Vec<Utente>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<Utente>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT id, email, nome, ruolo, attivo, deve_cambiare_password, creato_ms,
                        amministratore_piattaforma
                 FROM utenti ORDER BY email",
            )?;
            let righe = q
                .query_map([], |r| {
                    Ok(Utente {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        nome: r.get(2)?,
                        ruolo: Ruolo::da_testo(&r.get::<_, String>(3)?)
                            .unwrap_or(Ruolo::Sviluppatore),
                        attivo: r.get::<_, i64>(4)? != 0,
                        deve_cambiare_password: r.get::<_, i64>(5)? != 0,
                        creato_ms: r.get::<_, i64>(6)? as u64,
                        amministratore_piattaforma: r.get::<_, i64>(7)? != 0,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(righe)
        })
        .await?
    }

    /// The user with this email, if there is one (the email is the identity, and
    /// does not tell upper from lower case).
    pub async fn user_by_email(&self, email: &str) -> anyhow::Result<Option<Utente>> {
        let conn = self.conn.clone();
        let email = email.trim().to_string();
        task::spawn_blocking(move || -> anyhow::Result<Option<Utente>> {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            Ok(c.query_row(
                "SELECT id, email, nome, ruolo, attivo, deve_cambiare_password, creato_ms,
                        amministratore_piattaforma
                 FROM utenti WHERE email = ?1",
                params![email],
                |r| {
                    Ok(Utente {
                        id: r.get(0)?,
                        email: r.get(1)?,
                        nome: r.get(2)?,
                        ruolo: Ruolo::da_testo(&r.get::<_, String>(3)?)
                            .unwrap_or(Ruolo::Sviluppatore),
                        attivo: r.get::<_, i64>(4)? != 0,
                        deve_cambiare_password: r.get::<_, i64>(5)? != 0,
                        creato_ms: r.get::<_, i64>(6)? as u64,
                        amministratore_piattaforma: r.get::<_, i64>(7)? != 0,
                    })
                },
            )
            .optional()?)
        })
        .await?
    }

    /// Cambia la password e **chiude tutte le sessioni** di quell'utente.
    ///
    /// Non è zelo: se la password è stata cambiata perché si temeva fosse nota a qualcun altro,
    /// lasciare vive le sessioni aperte rende il cambio inutile — chi era dentro resta dentro.
    pub async fn cambia_password(&self, utente_id: i64, nuova: &str) -> anyhow::Result<()> {
        self.cambia_password_tenendo(utente_id, nuova, None).await
    }

    /// Come [`Identita::cambia_password`], ma puo **risparmiare una
    /// sessione**: quella con cui il cambio e stato chiesto.
    ///
    /// Cambiare la password chiude le sessioni, ed e giusto: se la vecchia
    /// password era nota a qualcun altro, le sessioni che ci stanno sopra sono
    /// sue quanto tue. Ma chiuderle **tutte** chiude anche quella di chi sta
    /// facendo il cambio in quel momento, e il risultato e che l'operazione
    /// riesce e la risposta successiva e un 401: l'IDE annuncia «sessione
    /// scaduta, riautenticati» un istante dopo un cambio andato a buon fine.
    ///
    /// Peggio nel caso che conta davvero, il cambio **obbligato** dopo un
    /// reset dall'amministrazione: li non si entra per scelta, si entra per
    /// forza, e l'unica azione concessa butta fuori chi la compie. Segnalato
    /// dal maintainer il 07-10-2026 — «se faccio il login in un progetto mi
    /// dice che e scaduta la sessione e devo riautenticarmi anche appena
    /// aperto».
    ///
    /// `tenere` e l'impronta del token da risparmiare. `None` le chiude tutte,
    /// ed e il comportamento giusto quando a cambiare la password e qualcun
    /// altro: li nessuna sessione aperta e quella di chi sta agendo.
    pub async fn cambia_password_tenendo(
        &self,
        utente_id: i64,
        nuova: &str,
        tenere: Option<&str>,
    ) -> anyhow::Result<()> {
        if nuova.len() < 8 {
            anyhow::bail!("la password deve essere di almeno 8 caratteri");
        }
        let hash = cifra_password(nuova)?;
        let risparmiata = tenere.map(impronta);
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            let n = c.execute(
                "UPDATE utenti SET hash_password = ?1, deve_cambiare_password = 0,
                                   aggiornato_ms = ?2 WHERE id = ?3",
                params![hash, ora_ms() as i64, utente_id],
            )?;
            if n == 0 {
                anyhow::bail!("nessun utente con id {utente_id}");
            }
            match risparmiata {
                Some(imp) => c.execute(
                    "DELETE FROM sessioni WHERE utente_id = ?1 AND impronta_token <> ?2",
                    params![utente_id, imp],
                )?,
                None => c.execute(
                    "DELETE FROM sessioni WHERE utente_id = ?1",
                    params![utente_id],
                )?,
            };
            Ok(())
        })
        .await?
    }

    /// Il cambio fatto **dall'interessato**: verifica quella attuale.
    ///
    /// Separata da [`Identita::reimposta_password`], che e il reset
    /// dell'amministratore: li la vecchia password non la si chiede perche chi
    /// resetta non la conosce, qui si deve chiedere perche altrimenti bastera
    /// trovare una sessione aperta per cambiarla.
    ///
    /// Spegne `deve_cambiare_password`: adesso quella password la conosce una
    /// persona sola.
    ///
    /// `sessione_corrente` e il token con cui la richiesta e arrivata: resta
    /// viva, tutte le altre no. Vedi [`Identita::cambia_password_tenendo`].
    pub async fn cambia_password_propria(
        &self,
        email: &str,
        attuale: &str,
        nuova: &str,
        sessione_corrente: Option<&str>,
    ) -> anyhow::Result<()> {
        if nuova.len() < 8 {
            anyhow::bail!("la nuova password deve essere di almeno 8 caratteri");
        }
        if !attuale.is_empty() && nuova == attuale {
            anyhow::bail!("la nuova password e uguale a quella attuale");
        }
        let chiave = email.trim().to_lowercase();
        let conn = self.conn.clone();
        let chiave_sql = chiave.clone();
        let trovato: Option<(i64, String)> = task::spawn_blocking(move || {
            let c = conn.lock().unwrap();
            c.query_row(
                "SELECT id, hash_password FROM utenti WHERE email = ?1 AND attivo = 1",
                params![chiave_sql],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten()
        })
        .await?;
        let Some((id, hash)) = trovato else {
            anyhow::bail!("nessun utente attivo con l'indirizzo «{email}»");
        };
        if !self.pin_proof_fresh(id) && !verifica_password(attuale, &hash) {
            anyhow::bail!("la password attuale non e corretta");
        }
        let fatto = self
            .cambia_password_tenendo(id, nuova, sessione_corrente)
            .await;
        if fatto.is_ok() {
            self.pin_proofs.lock().unwrap().remove(&id);
        }
        fatto
    }

    /// Did this user sign in with a PIN in the last ten minutes?
    fn pin_proof_fresh(&self, user_id: i64) -> bool {
        let mut m = self.pin_proofs.lock().unwrap();
        m.retain(|_, t| t.elapsed() < PIN_PROOF_TTL);
        m.contains_key(&user_id)
    }

    /// The same, by address: the change-password screen asks it to know
    /// whether to show the «current password» field.
    pub async fn pin_proof_fresh_for(&self, email: &str) -> bool {
        let conn = self.conn.clone();
        let e = email.trim().to_lowercase();
        let id: Option<i64> = task::spawn_blocking(move || {
            let c = conn.lock().unwrap();
            c.query_row("SELECT id FROM utenti WHERE email = ?1", params![e], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten()
        })
        .await
        .ok()
        .flatten();
        id.is_some_and(|id| self.pin_proof_fresh(id))
    }

    pub(crate) fn note_pin_proof(&self, user_id: i64) {
        self.pin_proofs
            .lock()
            .unwrap()
            .insert(user_id, std::time::Instant::now());
    }

    /// **Reimposta** la password dall'amministrazione.
    ///
    /// Diversa da [`Identita::cambia_password`], che è il cambio fatto
    /// dall'interessato, su due punti che contano:
    ///
    /// - lascia `deve_cambiare_password` **acceso**: la password l'ha scelta
    ///   qualcun altro, quindi la conoscono in due finché non la cambia lui;
    /// - chiude comunque tutte le sue sessioni. Un reset che lascia dentro chi
    ///   era già collegato non è un reset, e il caso in cui serve è proprio
    ///   quello in cui si teme che la password sia nota a qualcun altro.
    pub async fn reimposta_password(&self, utente_id: i64, nuova: &str) -> anyhow::Result<()> {
        if nuova.len() < 8 {
            anyhow::bail!("la password deve essere di almeno 8 caratteri");
        }
        let hash = cifra_password(nuova)?;
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            let n = c.execute(
                "UPDATE utenti SET hash_password = ?1, deve_cambiare_password = 1,
                                   aggiornato_ms = ?2 WHERE id = ?3",
                params![hash, ora_ms() as i64, utente_id],
            )?;
            if n == 0 {
                anyhow::bail!("nessun utente con id {utente_id}");
            }
            c.execute(
                "DELETE FROM sessioni WHERE utente_id = ?1",
                params![utente_id],
            )?;
            Ok(())
        })
        .await??;
        info!(
            utente = utente_id,
            "password reimpostata dall'amministrazione"
        );
        Ok(())
    }

    /// Riattiva un utente disattivato.
    ///
    /// Mancava: la console sapeva disattivare e non riaccendere, cioe la
    /// disattivazione era una porta a senso unico e l'unico rimedio era
    /// toccare il database a mano. Non ridà le sessioni — quelle erano cadute
    /// e vanno rifatte entrando — e non tocca la password.
    pub async fn riattiva(&self, utente_id: i64) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            let n = c.execute(
                // `chiuso_ms` si azzera: riattivare entro i 30 giorni è il modo
                // di ripensarci dopo aver chiuso l'account (schema 6).
                "UPDATE utenti SET attivo = 1, chiuso_ms = NULL, aggiornato_ms = ?1 WHERE id = ?2",
                params![ora_ms() as i64, utente_id],
            )?;
            if n == 0 {
                anyhow::bail!("nessun utente con id {utente_id}");
            }
            Ok(())
        })
        .await?
    }

    /// Disattiva un utente: non può più accedere e le sue sessioni cadono subito.
    ///
    /// Si disattiva invece di cancellare perché l'identità è citata dal registro di audit: un id
    /// che sparisce rende illeggibile la storia di chi ha fatto cosa.
    pub async fn disattiva(&self, utente_id: i64) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            // Non si resta senza nessuno che possa amministrare.
            //
            // Questa guardia mancava, e il 07-10-2026 il maintainer si e
            // disattivato da solo restando chiuso fuori: c'era il rifiuto su
            // «togli il ruolo all'ultimo amministratore», ma non su
            // «disattiva l'ultimo amministratore» — due strade per lo stesso
            // risultato, e ne era chiusa una. Una regola che vale per un
            // percorso e non per l'altro non e una regola.
            let altri: i64 = c.query_row(
                "SELECT COUNT(*) FROM utenti
                 WHERE amministratore_piattaforma = 1 AND attivo = 1 AND id != ?1",
                params![utente_id],
                |r| r.get(0),
            )?;
            let io_amministro: i64 = c
                .query_row(
                    "SELECT amministratore_piattaforma FROM utenti WHERE id = ?1 AND attivo = 1",
                    params![utente_id],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            if io_amministro == 1 && altri == 0 {
                anyhow::bail!(
                    "e l'ultimo amministratore di piattaforma attivo: disattivarlo \
                     chiuderebbe fuori tutti, te compreso"
                );
            }
            c.execute(
                "UPDATE utenti SET attivo = 0, aggiornato_ms = ?1 WHERE id = ?2",
                params![ora_ms() as i64, utente_id],
            )?;
            c.execute(
                "DELETE FROM sessioni WHERE utente_id = ?1",
                params![utente_id],
            )?;
            Ok(())
        })
        .await?
    }

    // ── Aziende ──────────────────────────────────────────────────────────────

    /// L'azienda implicita, creata da se la prima volta che serve.
    ///
    /// Le aziende esistono **sempre**: un'installazione singola ne ha una sola,
    /// mai mostrata (vedi lo schema). Questa funzione la crea quando ci sono
    /// utenti e nessuna azienda, e **vi iscrive tutti gli utenti esistenti**.
    ///
    /// Non e un caso di scuola: l'installazione di sviluppo ha gia un
    /// amministratore creato in Fase 1 e nessuna azienda, quindi il primo
    /// archivio ad attraversare questa migrazione e uno vero.
    /// Da una cartella alle aziende che non ce l'hanno.
    ///
    /// La colonna `cartella` e arrivata il 07-10-2026 con un valore
    /// predefinito vuoto, e le aziende **gia esistenti** se lo sono tenute.
    /// Una cartella vuota vuol dire «la radice stessa»: giusto per l'azienda
    /// implicita, sbagliato per tutte le altre. Due aziende cosi **sono** la
    /// radice, i loro progetti si mescolano con quelli di tutti, e la
    /// scansione a due livelli le salta perche non ha una sottocartella da
    /// guardare. Visto sull'installazione di sviluppo: `pixsys` e `sws`,
    /// create prima della funzione, erano entrambe la radice.
    ///
    /// Non sposta niente sul disco: assegna il nome della cartella, e la
    /// cartella nasce quando ci finisce dentro il primo progetto.
    pub async fn assicura_cartelle_aziende(&self) -> anyhow::Result<Vec<String>> {
        let conn = self.conn.clone();
        let sistemate = task::spawn_blocking(move || -> anyhow::Result<Vec<String>> {
            let c = conn.lock().unwrap();
            let senza: Vec<(i64, String)> = {
                let mut q = c.prepare(
                    "SELECT id, nome FROM aziende WHERE implicita = 0 AND cartella = ''",
                )?;
                let righe = q
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
                    .collect::<Result<Vec<_>, _>>()?;
                righe
            };
            let mut fatte = Vec::new();
            for (id, nome) in senza {
                // Stessa regola di `crea_azienda`: la cartella e unica quanto
                // il nome, e se e gia presa si aggiunge un numero.
                let mut cartella = Self::cartella_da_nome(&nome);
                let mut n = 2;
                while c
                    .query_row(
                        "SELECT 1 FROM aziende WHERE cartella = ?1",
                        params![cartella],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some()
                {
                    cartella = format!("{}-{n}", Self::cartella_da_nome(&nome));
                    n += 1;
                }
                c.execute(
                    "UPDATE aziende SET cartella = ?1, aggiornata_ms = ?2 WHERE id = ?3",
                    params![cartella, ora_ms() as i64, id],
                )?;
                fatte.push(format!("{nome} -> {cartella}"));
            }
            Ok(fatte)
        })
        .await??;
        if !sistemate.is_empty() {
            info!(aziende = ?sistemate, "assegnata la cartella ad aziende che non ne avevano");
        }
        Ok(sistemate)
    }

    pub async fn assicura_azienda_implicita(&self) -> anyhow::Result<Option<i64>> {
        let conn = self.conn.clone();
        let creata = task::spawn_blocking(move || -> anyhow::Result<Option<i64>> {
            let c = conn.lock().unwrap();
            let aziende: i64 = c.query_row("SELECT COUNT(*) FROM aziende", [], |r| r.get(0))?;
            if aziende > 0 {
                return Ok(None);
            }
            let utenti: i64 = c.query_row("SELECT COUNT(*) FROM utenti", [], |r| r.get(0))?;
            if utenti == 0 {
                // Installazione vergine: l'azienda nascera col primo utente,
                // cosi un archivio vuoto resta vuoto.
                return Ok(None);
            }
            let adesso = ora_ms();
            c.execute(
                "INSERT INTO aziende (nome, stato, implicita, creata_ms, aggiornata_ms)
                 VALUES (?1, 'approvata', 1, ?2, ?2)",
                params!["Questa installazione", adesso as i64],
            )?;
            let id = c.last_insert_rowid();
            // Tutti dentro, con il ruolo che gia hanno: chi era amministratore
            // dell'installazione lo e dell'azienda.
            c.execute(
                "INSERT OR IGNORE INTO membri (azienda_id, utente_id, ruolo)
                 SELECT ?1, id, ruolo FROM utenti",
                params![id],
            )?;
            Ok(Some(id))
        })
        .await??;
        if let Some(id) = creata {
            info!(
                azienda = id,
                "azienda implicita creata e popolata con gli utenti esistenti"
            );
        }
        Ok(creata)
    }

    /// Un'installazione non puo restare senza nessuno che possa amministrarla.
    ///
    /// **Perche serve, con il caso vero che l'ha rivelata**: la colonna
    /// `amministratore_piattaforma` e nata con lo schema 2, con valore 0 di
    /// default, e la regola «il primo utente lo e» vale solo alla creazione.
    /// Un'installazione che aveva gia utenti — come quella di sviluppo dopo la
    /// Fase 1 — si e quindi ritrovata con una console che **nessuno poteva
    /// aprire**: non un errore, una porta murata.
    ///
    /// Qui si ripara: se nessun utente attivo ha quel ruolo, lo prende il piu
    /// vecchio fra gli amministratori, o il piu vecchio in assoluto se nessuno
    /// lo e. La scelta del piu vecchio non e arbitraria: su
    /// un'installazione singola e chi l'ha creata col codice di primo accesso.
    pub async fn assicura_amministratore_piattaforma(&self) -> anyhow::Result<Option<String>> {
        let conn = self.conn.clone();
        let promosso = task::spawn_blocking(move || -> anyhow::Result<Option<String>> {
            let c = conn.lock().unwrap();
            let quanti: i64 = c.query_row(
                "SELECT COUNT(*) FROM utenti WHERE amministratore_piattaforma = 1 AND attivo = 1",
                [],
                |r| r.get(0),
            )?;
            if quanti > 0 {
                return Ok(None);
            }
            // Nessuno ATTIVO puo amministrare. Se non c'e nemmeno un utente
            // attivo, l'installazione e irrecuperabile dall'interfaccia: non
            // esiste nessuno con cui accedere per rimediare. In quel caso si
            // riattiva, oltre a promuovere.
            //
            // Successo per davvero il 07-10-2026, su dati veri.
            let attivi: i64 =
                c.query_row("SELECT COUNT(*) FROM utenti WHERE attivo = 1", [], |r| r.get(0))?;
            if attivi == 0 {
                c.execute(
                    "UPDATE utenti SET attivo = 1, aggiornato_ms = ?1 WHERE id = (
                         SELECT id FROM utenti WHERE da_confermare = 0
                         ORDER BY (ruolo = 'amministratore') DESC, id ASC LIMIT 1
                     )",
                    params![ora_ms() as i64],
                )?;
            }
            // Prima gli amministratori, poi chiunque: in ordine di anzianita.
            let scelto: Option<(i64, String)> = c
                .query_row(
                    "SELECT id, email FROM utenti WHERE attivo = 1
                     ORDER BY (ruolo = 'amministratore') DESC, id ASC LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((id, email)) = scelto else {
                return Ok(None); // nessun utente: niente da riparare
            };
            c.execute(
                "UPDATE utenti SET amministratore_piattaforma = 1, aggiornato_ms = ?1 WHERE id = ?2",
                params![ora_ms() as i64, id],
            )?;
            Ok(Some(email))
        })
        .await??;
        if let Some(ref email) = promosso {
            warn!(
                utente = %email,
                "nessun amministratore di piattaforma: promosso d'ufficio, \
                 altrimenti la console non sarebbe apribile da nessuno"
            );
        }
        Ok(promosso)
    }

    /// Il nome della cartella per un'azienda, ricavato dal nome.
    ///
    /// Minuscole, solo lettere, cifre e trattini. Non e un dettaglio estetico:
    /// quella stringa diventa una cartella sul disco di un server, e un nome
    /// d'azienda puo contenere spazi, accenti, barre e punti.
    pub fn cartella_da_nome(nome: &str) -> String {
        let s: String = nome
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let s = s.trim_matches('-').to_string();
        let s: String = s.chars().fold(String::new(), |mut acc, c| {
            if !(c == '-' && acc.ends_with('-')) {
                acc.push(c);
            }
            acc
        });
        if s.is_empty() {
            "azienda".to_string()
        } else {
            s.chars().take(48).collect()
        }
    }

    pub async fn crea_azienda(&self, nome: &str) -> anyhow::Result<Azienda> {
        let nome = nome.trim().to_string();
        if nome.is_empty() {
            anyhow::bail!("il nome dell'azienda non puo essere vuoto");
        }
        let cartella = Self::cartella_da_nome(&nome);
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Azienda> {
            let c = conn.lock().unwrap();
            let adesso = ora_ms();
            // La cartella dev'essere unica quanto il nome: due aziende che
            // si chiamano «Acme S.p.A.» e «Acme SpA» darebbero la stessa, e i
            // loro progetti finirebbero mescolati sul disco.
            let mut cartella = cartella.clone();
            let mut n = 2;
            while c
                .query_row(
                    "SELECT 1 FROM aziende WHERE cartella = ?1",
                    params![cartella],
                    |_| Ok(()),
                )
                .optional()?
                .is_some()
            {
                cartella = format!("{}-{n}", Self::cartella_da_nome(&nome));
                n += 1;
            }
            c.execute(
                "INSERT INTO aziende (nome, stato, implicita, cartella, creata_ms, aggiornata_ms)
                 VALUES (?1, 'in_prova', 0, ?2, ?3, ?3)",
                params![nome, cartella, adesso as i64],
            )
            .map_err(|e| match e {
                rusqlite::Error::SqliteFailure(f, _)
                    if f.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    anyhow::anyhow!("esiste gia un'azienda di nome «{nome}»")
                }
                altro => anyhow::anyhow!("creazione azienda: {altro}"),
            })?;
            Ok(Azienda {
                id: c.last_insert_rowid(),
                nome,
                cartella,
                stato: StatoAzienda::InProva,
                marchio: None,
                versione_predefinita: None,
                implicita: false,
                max_progetti_aperti: None,
                max_progetti_totali: None,
                max_pannelli: None,
                max_byte: None,
                personale: false,
                creata_ms: adesso,
                smtp_host: None,
                smtp_porta: None,
                smtp_da: None,
                smtp_utente: None,
                smtp_password: None,
                smtp_password_impostata: false,
                smtp_starttls: None,
            })
        })
        .await?
    }

    /// **Un'azienda a testa**: l'azienda personale di chi si registra da solo.
    ///
    /// E il cardine di `docs/archive/2026-10-26-aprire-sws-soligo-net.md`. Tutto
    /// quello che un utente esterno deve poter fare — vedere solo i propri
    /// progetti, non aprire la console, non invitare nessuno, avere un marchio
    /// assegnabile, abbinare un pannello — **il modello per azienda lo fa
    /// gia**. Non serve un concetto nuovo di «proprietario del progetto»:
    /// serve che chi si registra nasca con un'azienda sua.
    ///
    /// Due dettagli che non si indovinano:
    ///
    /// - **la cartella e `u<id>`, non derivata dal nome.** `cartella_da_nome`
    ///   normalizza, e due indirizzi come `mario@tizio.it` e `mario@caio.it`
    ///   finirebbero nella stessa cartella con un `-2` appiccicato dal ciclo
    ///   di disambiguazione — cioe la cartella di una persona dipenderebbe da
    ///   chi si e registrato prima. L'id della riga e unico per costruzione e
    ///   non cambia mai.
    /// - **il ruolo e `Sviluppatore`, non `Amministratore`.** E quello che
    ///   rende vere le altre due regole senza scriverle: `require_console`
    ///   rifiuta chi non amministra un'azienda, e `crea_utente` pure. Un
    ///   amministratore della propria azienda potrebbe invitare gente, che e
    ///   esattamente cio che il maintainer ha escluso.
    ///
    /// **Un'azienda senza amministratori e uno stato nuovo** per questo
    /// archivio: niente lo dava per impossibile, ma e bene saperlo.
    pub async fn crea_azienda_personale(
        &self,
        nome: &str,
        utente_id: i64,
        max_progetti_totali: Option<i64>,
    ) -> anyhow::Result<Azienda> {
        let nome = nome.trim().to_string();
        if nome.is_empty() {
            anyhow::bail!("il nome dell'azienda personale non puo essere vuoto");
        }
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Azienda> {
            let mut c = conn.lock().unwrap();
            let adesso = ora_ms();
            let tx = c.transaction()?;
            // La cartella definitiva vuole l'id, che si sa solo dopo l'insert:
            // si entra con una cartella provvisoria e si corregge subito, tutto
            // dentro la stessa transazione. `cartella` non ha un vincolo di
            // unicita in SQL — l'unicita la fa il codice — quindi il valore di
            // passaggio non puo rompere niente.
            tx.execute(
                "INSERT INTO aziende
                   (nome, stato, implicita, personale, cartella, max_progetti_totali,
                    max_pannelli, max_byte, creata_ms, aggiornata_ms)
                 VALUES (?1, 'in_prova', 0, 1, '', ?2, ?4, ?5, ?3, ?3)",
                params![
                    nome,
                    max_progetti_totali,
                    adesso as i64,
                    registrazione::PERSONAL_PANELS,
                    registrazione::PERSONAL_SPACE_BYTES
                ],
            )
            .map_err(|e| match e {
                rusqlite::Error::SqliteFailure(f, _)
                    if f.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    anyhow::anyhow!("esiste gia un'azienda di nome «{nome}»")
                }
                altro => anyhow::anyhow!("creazione azienda personale: {altro}"),
            })?;
            let id = tx.last_insert_rowid();
            let cartella = format!("u{id}");
            tx.execute(
                "UPDATE aziende SET cartella = ?1 WHERE id = ?2",
                params![cartella, id],
            )?;
            tx.execute(
                "INSERT INTO membri (azienda_id, utente_id, ruolo) VALUES (?1, ?2, ?3)",
                params![id, utente_id, Ruolo::Sviluppatore.come_testo()],
            )?;
            tx.commit()?;
            Ok(Azienda {
                id,
                nome,
                cartella,
                stato: StatoAzienda::InProva,
                marchio: None,
                versione_predefinita: None,
                implicita: false,
                max_progetti_aperti: None,
                max_progetti_totali,
                max_pannelli: Some(registrazione::PERSONAL_PANELS),
                max_byte: Some(registrazione::PERSONAL_SPACE_BYTES),
                personale: true,
                creata_ms: adesso,
                smtp_host: None,
                smtp_porta: None,
                smtp_da: None,
                smtp_utente: None,
                smtp_password: None,
                smtp_password_impostata: false,
                smtp_starttls: None,
            })
        })
        .await?
    }

    /// Why a user may not come in yet: `Some` when **every** company of theirs
    /// is a sign-up workspace that is not approved. A platform administrator,
    /// a member of any other company and a user with no company are free.
    pub async fn approval_hold(&self, user_id: i64) -> anyhow::Result<Option<StatoAzienda>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Option<StatoAzienda>> {
            let c = conn.lock().unwrap();
            let admin: i64 = c.query_row(
                "SELECT amministratore_piattaforma FROM utenti WHERE id = ?1",
                params![user_id],
                |r| r.get(0),
            )?;
            if admin != 0 {
                return Ok(None);
            }
            let mut q = c.prepare(
                "SELECT a.personale, a.stato FROM membri m
                 JOIN aziende a ON a.id = m.azienda_id WHERE m.utente_id = ?1",
            )?;
            let all = q
                .query_map(params![user_id], |r| {
                    Ok((r.get::<_, i64>(0)? != 0, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut held = None;
            for (personal, state) in all {
                let state = StatoAzienda::da_testo(&state);
                if !personal || state == StatoAzienda::Approvata {
                    return Ok(None);
                }
                held = Some(state);
            }
            Ok(held)
        })
        .await?
    }

    /// The addresses of the active members of a company.
    pub async fn member_emails(&self, company_id: i64) -> anyhow::Result<Vec<String>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<String>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT u.email FROM membri m JOIN utenti u ON u.id = m.utente_id
                 WHERE m.azienda_id = ?1 AND u.attivo = 1 AND u.email LIKE '%@%'",
            )?;
            let rows = q.query_map(params![company_id], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?
    }

    /// Sign-up workspaces that wait for the approval since before `older_than_ms`
    /// and were not in a reminder yet: `(company id, company name)`.
    pub async fn sign_ups_to_remind(
        &self,
        older_than_ms: u64,
    ) -> anyhow::Result<Vec<(i64, String)>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<(i64, String)>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT id, nome FROM aziende
                 WHERE personale = 1 AND stato = 'in_prova' AND creata_ms <= ?1
                   AND id NOT IN (SELECT company_id FROM approval_reminders)
                 ORDER BY id",
            )?;
            let rows = q.query_map(params![older_than_ms as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?
    }

    pub async fn mark_reminded(&self, companies: Vec<i64>, now_ms: u64) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            for id in companies {
                c.execute(
                    "INSERT OR REPLACE INTO approval_reminders (company_id, sent_ms) VALUES (?1, ?2)",
                    params![id, now_ms as i64],
                )?;
            }
            Ok(())
        })
        .await?
    }

    /// Refuses a sign-up that still waits: the workspace goes, and with it the
    /// accounts that signed up by themselves and belong to nothing else. `None`
    /// for any other company — an approved or suspended one holds work, and a
    /// company made in the console was never a request.
    pub async fn reject_sign_up(&self, company_id: i64) -> anyhow::Result<Option<RejectedSignUp>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Option<RejectedSignUp>> {
            let mut c = conn.lock().unwrap();
            let tx = c.transaction()?;
            let found: Option<(String, String)> = tx
                .query_row(
                    "SELECT nome, cartella FROM aziende
                     WHERE id = ?1 AND personale = 1 AND implicita = 0 AND stato = 'in_prova'",
                    params![company_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((name, folder)) = found else {
                return Ok(None);
            };
            let leaving: Vec<(i64, String)> = {
                let mut q = tx.prepare(
                    "SELECT u.id, u.email FROM utenti u JOIN membri m ON m.utente_id = u.id
                     WHERE m.azienda_id = ?1 AND u.da_se = 1 AND u.amministratore_piattaforma = 0
                       AND (SELECT COUNT(*) FROM membri n WHERE n.utente_id = u.id) = 1",
                )?;
                let rows = q.query_map(params![company_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            tx.execute("DELETE FROM aziende WHERE id = ?1", params![company_id])?;
            for (id, _) in &leaving {
                tx.execute("DELETE FROM utenti WHERE id = ?1", params![id])?;
            }
            tx.commit()?;
            Ok(Some(RejectedSignUp {
                name,
                folder,
                emails: leaving.into_iter().map(|(_, e)| e).collect(),
            }))
        })
        .await?
    }

    /// The addresses of the active platform administrators.
    pub async fn platform_admin_emails(&self) -> anyhow::Result<Vec<String>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<String>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT email FROM utenti
                 WHERE amministratore_piattaforma = 1 AND attivo = 1 AND email LIKE '%@%'
                 ORDER BY id",
            )?;
            let rows = q.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?
    }

    pub async fn elenca_aziende(&self) -> anyhow::Result<Vec<Azienda>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<Azienda>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare(
                "SELECT id, nome, stato, marchio, versione_predefinita, implicita,
                        max_progetti_aperti, max_pannelli, max_byte, creata_ms, cartella,
                        max_progetti_totali, personale,
                        smtp_host, smtp_porta, smtp_da, smtp_utente, smtp_password,
                        smtp_starttls
                 FROM aziende ORDER BY implicita DESC, nome",
            )?;
            let righe = q
                .query_map([], |r| {
                    Ok(Azienda {
                        id: r.get(0)?,
                        nome: r.get(1)?,
                        stato: StatoAzienda::da_testo(&r.get::<_, String>(2)?),
                        marchio: r.get(3)?,
                        versione_predefinita: r.get(4)?,
                        implicita: r.get::<_, i64>(5)? != 0,
                        max_progetti_aperti: r.get(6)?,
                        max_pannelli: r.get(7)?,
                        max_byte: r.get(8)?,
                        creata_ms: r.get::<_, i64>(9)? as u64,
                        cartella: r.get(10)?,
                        max_progetti_totali: r.get(11)?,
                        personale: r.get::<_, i64>(12)? != 0,
                        smtp_host: r.get(13)?,
                        smtp_porta: r.get(14)?,
                        smtp_da: r.get(15)?,
                        smtp_utente: r.get(16)?,
                        smtp_password_impostata: r
                            .get::<_, Option<String>>(17)?
                            .is_some_and(|p| !p.is_empty()),
                        smtp_password: r.get(17)?,
                        smtp_starttls: r.get::<_, Option<i64>>(18)?.map(|v| v != 0),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(righe)
        })
        .await?
    }

    /// Cambia un'azienda. I campi `None` restano come sono; per svuotare un
    /// campo nullable si passa `Some(None)` — la distinzione fra «non toccare»
    /// e «metti a vuoto» non si puo esprimere con un `Option` solo.
    pub async fn aggiorna_azienda(&self, id: i64, m: ModificaAzienda) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            let implicita: i64 = c
                .query_row(
                    "SELECT implicita FROM aziende WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(|_| anyhow::anyhow!("nessuna azienda con id {id}"))?;
            if implicita != 0 && m.nome.is_some() {
                // Rinominarla non serve a nessuno: non si vede da nessuna parte.
                anyhow::bail!("l'azienda implicita non si rinomina");
            }
            if let Some(v) = m.nome {
                c.execute("UPDATE aziende SET nome = ?1 WHERE id = ?2", params![v, id])?;
            }
            if let Some(v) = m.stato {
                c.execute(
                    "UPDATE aziende SET stato = ?1 WHERE id = ?2",
                    params![v.come_testo(), id],
                )?;
            }
            if let Some(v) = m.marchio {
                // **Un marchio e di una sola azienda.** Regola del maintainer
                // dell'08-10-2026: «ogni Company usa di default SWS oppure
                // puo avere un brand suo custom ed e uno solo ed esclusivo
                // (non ci saranno per esempio 2 company col brand Pixsys ma
                // al massimo lo duplichero in due)».
                //
                // Non e una convenzione da ricordare: se due aziende
                // condividessero un marchio, la console di ciascuna
                // mostrerebbe un marchio che parla anche per l'altra, e
                // cambiarlo per una lo cambierebbe per tutte e due senza che
                // nessuna delle due lo sappia.
                //
                // `NULL` e il caso normale e non si vincola: vuol dire «il
                // marchio standard», che e di tutti.
                if let Some(nome) = v.as_deref() {
                    let altra: Option<String> = c
                        .query_row(
                            "SELECT nome FROM aziende WHERE marchio = ?1 AND id != ?2",
                            params![nome, id],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if let Some(altra) = altra {
                        anyhow::bail!(
                            "il marchio «{nome}» e gia di «{altra}»: un marchio e di una sola \
                             azienda. Duplicalo con un altro nome se serve a tutte e due."
                        );
                    }
                }
                c.execute(
                    "UPDATE aziende SET marchio = ?1 WHERE id = ?2",
                    params![v, id],
                )?;
            }
            if let Some(v) = m.versione_predefinita {
                c.execute(
                    "UPDATE aziende SET versione_predefinita = ?1 WHERE id = ?2",
                    params![v, id],
                )?;
            }
            for (campo, valore) in [
                ("max_progetti_aperti", m.max_progetti_aperti),
                ("max_progetti_totali", m.max_progetti_totali),
                ("max_pannelli", m.max_pannelli),
                ("max_byte", m.max_byte),
                ("smtp_porta", m.smtp_porta),
            ] {
                if let Some(v) = valore {
                    c.execute(
                        &format!("UPDATE aziende SET {campo} = ?1 WHERE id = ?2"),
                        params![v, id],
                    )?;
                }
            }
            // La posta dell'azienda (schema 7): un secondo ciclo per le colonne
            // di testo, perche il primo e tipato sugli interi.
            for (campo, valore) in [
                ("smtp_host", m.smtp_host),
                ("smtp_da", m.smtp_da),
                ("smtp_utente", m.smtp_utente),
                ("smtp_password", m.smtp_password),
            ] {
                if let Some(v) = valore {
                    c.execute(
                        &format!("UPDATE aziende SET {campo} = ?1 WHERE id = ?2"),
                        params![v, id],
                    )?;
                }
            }
            if let Some(v) = m.smtp_starttls {
                c.execute(
                    "UPDATE aziende SET smtp_starttls = ?1 WHERE id = ?2",
                    params![v.map(i64::from), id],
                )?;
            }
            c.execute(
                "UPDATE aziende SET aggiornata_ms = ?1 WHERE id = ?2",
                params![ora_ms() as i64, id],
            )?;
            Ok(())
        })
        .await?
    }

    /// Iscrive un utente a un'azienda, o ne cambia il ruolo.
    /// Il **nome** e il **ruolo** di un utente. L'email no: e la sua identita
    /// e la chiave con cui il registro di audit lo cita.
    ///
    /// `None` vuol dire «non toccare», non «svuota»: un pannello che salva
    /// tutto insieme manda anche i campi che non ha cambiato, e distinguere
    /// «assente» da «vuoto» e l'unico modo perche svuotare un nome resti
    /// possibile senza diventare un incidente.
    pub async fn aggiorna_utente(
        &self,
        utente_id: i64,
        nome: Option<&str>,
        ruolo: Option<Ruolo>,
    ) -> anyhow::Result<()> {
        if nome.is_none() && ruolo.is_none() {
            return Ok(());
        }
        let nome = nome.map(|v| v.trim().to_string());
        let ruolo = ruolo.map(|r| r.come_testo().to_string());
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            if let Some(n) = nome {
                c.execute(
                    "UPDATE utenti SET nome = ?1, aggiornato_ms = ?2 WHERE id = ?3",
                    params![n, ora_ms() as i64, utente_id],
                )?;
            }
            if let Some(r) = ruolo {
                c.execute(
                    "UPDATE utenti SET ruolo = ?1, aggiornato_ms = ?2 WHERE id = ?3",
                    params![r, ora_ms() as i64, utente_id],
                )?;
            }
            Ok(())
        })
        .await?
    }

    /// Sostituisce **tutte** le appartenenze di un utente con quelle date.
    ///
    /// Non una serie di `iscrivi`/`disiscrivi`: il pannello della console
    /// salva lo stato che si vede, e mandarlo come differenze vorrebbe dire
    /// calcolarle da una parte e applicarle dall'altra, con il rischio che un
    /// errore a meta lasci l'utente in uno stato che nessuno ha chiesto. Qui
    /// arriva l'elenco intero e si applica **in una transazione**: o c'e tutto
    /// o non c'e niente.
    pub async fn imposta_appartenenze(
        &self,
        utente_id: i64,
        volute: Vec<(i64, Ruolo)>,
    ) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let mut c = conn.lock().unwrap();
            let tx = c.transaction()?;
            tx.execute(
                "DELETE FROM membri WHERE utente_id = ?1",
                params![utente_id],
            )?;
            for (azienda_id, ruolo) in &volute {
                // L'azienda deve esistere: una chiave straniera che punta nel
                // vuoto renderebbe l'utente membro di niente, e l'elenco delle
                // sue aziende lo salterebbe in silenzio.
                let esiste: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM aziende WHERE id = ?1",
                        params![azienda_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if esiste.is_none() {
                    anyhow::bail!("nessuna azienda con id {azienda_id}");
                }
                tx.execute(
                    "INSERT INTO membri (azienda_id, utente_id, ruolo) VALUES (?1, ?2, ?3)",
                    params![azienda_id, utente_id, ruolo.come_testo()],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await?
    }

    pub async fn iscrivi(
        &self,
        azienda_id: i64,
        utente_id: i64,
        ruolo: Ruolo,
    ) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO membri (azienda_id, utente_id, ruolo) VALUES (?1, ?2, ?3)
                 ON CONFLICT(azienda_id, utente_id) DO UPDATE SET ruolo = excluded.ruolo",
                params![azienda_id, utente_id, ruolo.come_testo()],
            )?;
            Ok(())
        })
        .await?
    }

    /// Toglie un utente da un'azienda.
    ///
    /// Non tocca l'utente: resta, con le sue altre appartenenze. Togliere
    /// qualcuno da un'azienda e un'altra cosa dal disattivarlo, e confonderle
    /// significherebbe che per escluderlo da un cliente lo si chiude fuori da
    /// tutti.
    pub async fn disiscrivi(&self, azienda_id: i64, utente_id: i64) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            c.execute(
                "DELETE FROM membri WHERE azienda_id = ?1 AND utente_id = ?2",
                params![azienda_id, utente_id],
            )?;
            Ok(())
        })
        .await?
    }

    /// Le aziende di cui un utente fa parte, con il suo ruolo in ciascuna.
    pub async fn aziende_di(&self, utente_id: i64) -> anyhow::Result<Vec<(i64, Ruolo)>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<(i64, Ruolo)>> {
            let c = conn.lock().unwrap();
            let mut q = c.prepare("SELECT azienda_id, ruolo FROM membri WHERE utente_id = ?1")?;
            let righe = q
                .query_map(params![utente_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(righe
                .into_iter()
                .map(|(a, r)| (a, Ruolo::da_testo(&r).unwrap_or(Ruolo::Sviluppatore)))
                .collect())
        })
        .await?
    }

    /// How many members each company has: company id → number. A company
    /// with no member is not in the map.
    pub async fn count_members(&self) -> anyhow::Result<std::collections::HashMap<i64, i64>> {
        let conn = self.conn.clone();
        task::spawn_blocking(
            move || -> anyhow::Result<std::collections::HashMap<i64, i64>> {
                let c = conn.lock().unwrap();
                let mut q =
                    c.prepare("SELECT azienda_id, COUNT(*) FROM membri GROUP BY azienda_id")?;
                let rows = q
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
                    .collect::<Result<_, _>>()?;
                Ok(rows)
            },
        )
        .await?
    }

    /// Promuove o toglie l'amministratore di piattaforma.
    pub async fn imposta_amministratore_piattaforma(
        &self,
        utente_id: i64,
        valore: bool,
    ) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.lock().unwrap();
            if !valore {
                // Non si resta senza nessuno che possa approvare: e la stessa
                // regola per cui `hmi-auth` rifiuta di togliere l'ultimo Admin.
                let altri: i64 = c.query_row(
                    "SELECT COUNT(*) FROM utenti
                     WHERE amministratore_piattaforma = 1 AND attivo = 1 AND id != ?1",
                    params![utente_id],
                    |r| r.get(0),
                )?;
                if altri == 0 {
                    anyhow::bail!(
                        "e l'ultimo amministratore di piattaforma: toglierlo lascerebbe \
                         l'installazione senza nessuno che possa approvare le aziende"
                    );
                }
            }
            c.execute(
                "UPDATE utenti SET amministratore_piattaforma = ?1, aggiornato_ms = ?2 WHERE id = ?3",
                params![valore as i64, ora_ms() as i64, utente_id],
            )?;
            Ok(())
        })
        .await?
    }

    // ── limite ai tentativi ──────────────────────────────────────────────────

    fn blocco_residuo(&self, chiave: &str) -> Option<Duration> {
        let mappa = self.fallimenti.lock().unwrap();
        let f = mappa.get(chiave)?;
        let fino = f.bloccato_fino?;
        let adesso = Instant::now();
        (fino > adesso).then(|| fino - adesso)
    }

    fn segna_fallimento(&self, chiave: &str) {
        let mut mappa = self.fallimenti.lock().unwrap();
        let adesso = Instant::now();
        let f = mappa.entry(chiave.to_string()).or_insert(Fallimenti {
            inizio: adesso,
            quanti: 0,
            bloccato_fino: None,
        });
        if adesso.duration_since(f.inizio) > FINESTRA {
            f.inizio = adesso;
            f.quanti = 0;
            f.bloccato_fino = None;
        }
        f.quanti += 1;
        if f.quanti >= TENTATIVI_MAX {
            f.bloccato_fino = Some(adesso + FINESTRA);
            warn!(utente = %chiave, "troppi tentativi di accesso: bloccato");
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    async fn archivio() -> (Identita, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let id = Identita::apri(dir.path().join("identita.db"))
            .await
            .unwrap();
        (id, dir)
    }

    #[tokio::test]
    async fn user_by_email_does_not_tell_upper_from_lower_case() {
        let (id, _d) = archivio().await;
        id.crea_utente(
            "M@Soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        let u = id.user_by_email("  m@soligo.NET ").await.unwrap().unwrap();
        assert_eq!(u.nome, "Mauro");
        assert!(id
            .user_by_email("altro@soligo.net")
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn archivio_nuovo_non_ha_utenti() {
        let (id, _d) = archivio().await;
        assert!(!id.ha_utenti().await.unwrap());
    }

    #[tokio::test]
    async fn crea_e_accede() {
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        assert!(id.ha_utenti().await.unwrap());
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        assert_eq!(a.utente.id, u.id);
        assert_eq!(a.utente.ruolo, Ruolo::Amministratore);
        assert!(id.valida(&a.token).await.is_some());
    }

    #[tokio::test]
    async fn email_non_distingue_maiuscole() {
        let (id, _d) = archivio().await;
        id.crea_utente(
            "M@Soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        // Chi si registra con la maiuscola e accede con la minuscola è la stessa persona.
        assert!(id.accedi("m@soligo.net", "unapassword").await.is_ok());
        // E non deve poterne nascere un secondo che sembra diverso.
        let doppio = id
            .crea_utente(
                "m@SOLIGO.NET",
                "Altro",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await;
        assert!(doppio.is_err(), "due utenti con lo stesso indirizzo");
    }

    #[tokio::test]
    async fn password_sbagliata_e_utente_inesistente_danno_lo_stesso_esito() {
        let (id, _d) = archivio().await;
        id.crea_utente(
            "m@soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        assert_eq!(
            id.accedi("m@soligo.net", "sbagliata").await.unwrap_err(),
            Rifiuto::CredenzialiErrate
        );
        assert_eq!(
            id.accedi("nessuno@soligo.net", "unapassword")
                .await
                .unwrap_err(),
            Rifiuto::CredenzialiErrate
        );
    }

    #[tokio::test]
    async fn il_token_non_e_in_chiaro_nel_database() {
        // Questo test è stato riscritto il 06-10-2026 perché la prima versione non provava
        // nulla: leggeva il solo `identita.db` e, in modalità WAL, la scrittura stava ancora nel
        // registro `-wal`. Il file principale era vuoto, quindi «il token non c'è» passava anche
        // se il token fosse stato salvato in chiaro. Ora si guardano TUTTI i file del database, e
        // si verifica anche il verso positivo: che l'impronta ci sia davvero.
        let (id, _d) = archivio().await;
        id.crea_utente(
            "m@soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();

        let base = id.percorso().to_path_buf();
        let mut grezzo = Vec::new();
        for suffisso in ["", "-wal", "-shm"] {
            let p = base.with_file_name(format!(
                "{}{suffisso}",
                base.file_name().unwrap().to_string_lossy()
            ));
            if let Ok(mut b) = std::fs::read(&p) {
                grezzo.append(&mut b);
            }
        }
        let testo = String::from_utf8_lossy(&grezzo);
        assert!(
            !testo.contains(&a.token),
            "il token è finito in chiaro nei file del database"
        );
        assert!(
            testo.contains(&impronta(&a.token)),
            "l'impronta non si trova: il test non sta guardando dove scrive il database"
        );
    }

    #[tokio::test]
    async fn la_sessione_sopravvive_alla_riapertura() {
        // È metà del motivo per cui questo crate non tiene le sessioni in RAM: dietro un gateway
        // che riavvia i container, una sessione in memoria butta fuori l'utente a ogni riavvio.
        let dir = tempfile::tempdir().unwrap();
        let percorso = dir.path().join("identita.db");
        let token = {
            let id = Identita::apri(&percorso).await.unwrap();
            id.crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
            id.accedi("m@soligo.net", "unapassword")
                .await
                .unwrap()
                .token
        };
        let id2 = Identita::apri(&percorso).await.unwrap();
        assert!(
            id2.valida(&token).await.is_some(),
            "la sessione non è sopravvissuta alla riapertura dell'archivio"
        );
    }

    /// Un archivio v2 si apre e la colonna prende il nome vero.
    ///
    /// `max_progetti` nasceva dalla decisione 23 come «numero di progetti»;
    /// dall'08-10-2026 contiene «quanti se ne possono tenere **aperti
    /// insieme**», che e un'altra cosa. Rinominarla non e stile: un nome che
    /// dice il contrario del contenuto e il guasto che nessuno strumento
    /// vede, finche qualcuno non legge il nome e ci crede.
    #[tokio::test]
    async fn la_colonna_delle_quote_prende_il_nome_vero() {
        let d = tempfile::tempdir().unwrap();
        let percorso = d.path().join("identita.db");

        // Un archivio come lo scriveva la v2, con il nome vecchio e un valore
        // dentro: il valore deve sopravvivere alla rinomina.
        {
            let c = rusqlite::Connection::open(&percorso).unwrap();
            c.execute_batch(
                "CREATE TABLE aziende (
                    id INTEGER PRIMARY KEY, nome TEXT NOT NULL, stato TEXT NOT NULL DEFAULT 'in_prova',
                    implicita INTEGER NOT NULL DEFAULT 0, marchio TEXT, versione_predefinita TEXT,
                    max_progetti INTEGER, max_pannelli INTEGER, max_byte INTEGER,
                    cartella TEXT NOT NULL DEFAULT '', creata_ms INTEGER NOT NULL DEFAULT 0,
                    aggiornata_ms INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO aziende (id, nome, max_progetti) VALUES (1, 'Acme', 3);
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }

        let id = Identita::apri(&percorso).await.unwrap();
        let aziende = id.elenca_aziende().await.unwrap();
        let acme = aziende.iter().find(|a| a.nome == "Acme").unwrap();
        assert_eq!(
            acme.max_progetti_aperti,
            Some(3),
            "il valore si e perso nella rinomina"
        );

        let versione: i64 = {
            let c = id.conn.lock().unwrap();
            c.query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(
            versione, 11,
            "schema 11: the 1 GB of the sign-up workspaces (18-12-2026); 10 the trash of companies and users (11-12-2026); 9 two-factor authentication; 8 the user's AI keys, 7 the company's mail"
        );
        // Lo schema 7 aggiunge la posta dell'azienda anche a un archivio v2,
        // vuota: l'azienda continua a usare la posta dell'installazione.
        {
            let c = id.conn.lock().unwrap();
            assert!(ha_colonna(&c, "aziende", "smtp_host"));
            assert!(ha_colonna(&c, "aziende", "smtp_starttls"));
        }
        assert_eq!(acme.smtp_host, None);
        assert!(!acme.smtp_password_impostata);

        // E le colonne dello schema 4 ci sono, con i valori che lasciano
        // l'archivio com'era: nessuna azienda di prima e personale, e nessuna
        // ha un tetto sul numero di progetti.
        assert!(!acme.personale);
        assert_eq!(acme.max_progetti_totali, None);
    }

    /// **Un'azienda a testa**, il cardine di
    /// `docs/archive/2026-10-26-aprire-sws-soligo-net.md`.
    #[tokio::test]
    async fn chi_si_registra_nasce_con_un_azienda_sua() {
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "mario@tizio.it",
                "Mario",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let a = id
            .crea_azienda_personale("mario@tizio.it", u.id, Some(3))
            .await
            .unwrap();

        assert!(
            a.personale,
            "e questo che la distingue da un cliente in console"
        );
        assert!(
            !a.implicita,
            "`implicita` e un'altra cosa: l'azienda unica di un'installazione"
        );
        assert_eq!(
            a.cartella,
            format!("u{}", a.id),
            "la cartella e l'id, non il nome"
        );
        assert_eq!(a.max_progetti_totali, Some(3));
        assert_eq!(
            id.aziende_di(u.id).await.unwrap(),
            vec![(a.id, Ruolo::Sviluppatore)],
            "Amministratore gli lascerebbe aprire la console e invitare gente"
        );

        // E rileggendola dall'archivio dice le stesse cose.
        let riletta = id
            .elenca_aziende()
            .await
            .unwrap()
            .into_iter()
            .find(|x| x.id == a.id)
            .expect("l'azienda personale si elenca come le altre");
        assert!(riletta.personale);
        assert_eq!(riletta.cartella, a.cartella);
        assert_eq!(riletta.max_progetti_totali, Some(3));
    }

    /// Schema 11 (18-12-2026): the sign-up workspaces made before the 1 GB
    /// quota get it at the first opening, once. A company made by hand keeps
    /// «no limit», and a «no limit» set later from the console survives the
    /// next opening.
    #[tokio::test]
    async fn the_sign_up_workspaces_of_before_get_the_1_gb_once() {
        let d = tempfile::tempdir().unwrap();
        let percorso = d.path().join("identita.db");
        let (personale, cliente) = {
            let id = Identita::apri(&percorso).await.unwrap();
            let u = id
                .crea_utente(
                    "mario@tizio.it",
                    "M",
                    "unapassword",
                    Ruolo::Sviluppatore,
                    false,
                )
                .await
                .unwrap();
            let p = id
                .crea_azienda_personale("mario@tizio.it", u.id, Some(3))
                .await
                .unwrap();
            assert_eq!(p.max_byte, Some(registrazione::PERSONAL_SPACE_BYTES));
            let c = id.crea_azienda("Acme").await.unwrap();
            // The archive as a gateway before 18-12-2026 left it.
            let conn = id.conn.lock().unwrap();
            conn.execute("UPDATE aziende SET max_byte = NULL", [])
                .unwrap();
            conn.pragma_update(None, "user_version", 10).unwrap();
            (p.id, c.id)
        };
        let leggi = |id: &Identita| {
            let c = id.conn.lock().unwrap();
            let q = |a: i64| -> Option<i64> {
                c.query_row("SELECT max_byte FROM aziende WHERE id = ?1", [a], |r| {
                    r.get(0)
                })
                .unwrap()
            };
            (q(personale), q(cliente))
        };

        let id = Identita::apri(&percorso).await.unwrap();
        assert_eq!(
            leggi(&id),
            (Some(registrazione::PERSONAL_SPACE_BYTES), None),
            "the sign-up workspace gets 1 GB, the company made by hand stays as it was"
        );
        // The console sets «no limit» on the workspace: the next opening must
        // not put the 1 GB back.
        id.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE aziende SET max_byte = NULL WHERE id = ?1",
                [personale],
            )
            .unwrap();
        drop(id);
        let id = Identita::apri(&percorso).await.unwrap();
        assert_eq!(leggi(&id), (None, None), "the backfill runs once");
    }

    /// Due indirizzi che normalizzano allo stesso nome: le cartelle devono
    /// restare diverse, e **non** dipendere da chi si e registrato prima.
    ///
    /// E la ragione per cui la cartella e `u<id>` e non `cartella_da_nome`:
    /// quella avrebbe dato `mario-tizio-it` e `mario-caio-it`, che qui vanno
    /// bene, ma `mario@tizio.it` e `Mario@Tizio.IT` no — e su un'istanza
    /// aperta a sconosciuti la cartella di una persona non puo dipendere
    /// dall'ordine di arrivo.
    #[tokio::test]
    async fn due_aziende_personali_non_condividono_la_cartella() {
        let (id, _d) = archivio().await;
        let a = id
            .crea_utente(
                "mario@tizio.it",
                "M",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let b = id
            .crea_utente(
                "mario@caio.it",
                "M",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let aa = id
            .crea_azienda_personale("mario@tizio.it", a.id, Some(3))
            .await
            .unwrap();
        let bb = id
            .crea_azienda_personale("mario@caio.it", b.id, Some(3))
            .await
            .unwrap();
        // Each personal company has its one member (the console shows the number).
        let members = id.count_members().await.unwrap();
        assert_eq!(members.get(&aa.id), Some(&1));
        assert_eq!(members.get(&bb.id), Some(&1));
        assert_ne!(aa.cartella, bb.cartella);
        assert_ne!(aa.cartella, "");
        assert_ne!(
            bb.cartella, "",
            "la radice e dell'azienda implicita, di nessun altro"
        );
    }

    /// Un marchio e di una sola azienda: assegnarlo a una seconda si rifiuta.
    ///
    /// Regola del maintainer dell'08-10-2026. Il caso normale — `NULL`, cioe
    /// il marchio standard — resta di tutte.
    #[tokio::test]
    async fn un_marchio_e_di_una_sola_azienda() {
        let (id, _d) = archivio().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        let b = id.crea_azienda("Rossi").await.unwrap();

        let con_marchio = |m: Option<&str>| ModificaAzienda {
            marchio: Some(m.map(|x| x.to_string())),
            ..Default::default()
        };

        id.aggiorna_azienda(a.id, con_marchio(Some("pixsys")))
            .await
            .unwrap();

        let e = id
            .aggiorna_azienda(b.id, con_marchio(Some("pixsys")))
            .await
            .unwrap_err()
            .to_string();
        assert!(e.contains("pixsys") && e.contains("Acme"), "{e}");

        // Riassegnarlo a chi ce l'ha gia non e un conflitto con se stessa.
        id.aggiorna_azienda(a.id, con_marchio(Some("pixsys")))
            .await
            .unwrap();

        // Il marchio standard — nessun marchio — resta di tutte.
        id.aggiorna_azienda(a.id, con_marchio(None)).await.unwrap();
        id.aggiorna_azienda(b.id, con_marchio(None)).await.unwrap();

        // E liberato, si puo dare a un'altra.
        id.aggiorna_azienda(b.id, con_marchio(Some("pixsys")))
            .await
            .unwrap();
    }

    /// Un'azienda nata prima della colonna `cartella` ne riceve una
    /// all'apertura dell'archivio.
    ///
    /// Senza, quelle aziende **sono** la radice dei progetti: i loro progetti
    /// si mescolano con quelli di tutti e la scansione a due livelli le salta.
    /// Successo davvero, su `pixsys` e `sws` dell'installazione di sviluppo.
    #[tokio::test]
    async fn un_azienda_senza_cartella_ne_riceve_una() {
        let (id, _d) = archivio().await;
        // Prima l'azienda implicita, che nasce solo se un utente esiste: serve
        // per provare che la migrazione NON la tocca.
        id.crea_utente(
            "m@soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        assert!(id.assicura_azienda_implicita().await.unwrap().is_some());
        let a = id.crea_azienda("Pixsys").await.unwrap();
        let b = id.crea_azienda("Acme").await.unwrap();
        // Si riporta la situazione di allora: cartella vuota, come la metteva
        // il valore predefinito della colonna appena aggiunta.
        {
            let c = id.conn.lock().unwrap();
            c.execute(
                "UPDATE aziende SET cartella = '' WHERE id IN (?1, ?2)",
                params![a.id, b.id],
            )
            .unwrap();
        }

        let sistemate = id.assicura_cartelle_aziende().await.unwrap();
        assert_eq!(sistemate.len(), 2, "sistemate: {sistemate:?}");

        let dopo = id.elenca_aziende().await.unwrap();
        for x in dopo.iter().filter(|x| !x.implicita) {
            assert!(
                !x.cartella.is_empty(),
                "«{}» e rimasta senza cartella",
                x.nome
            );
        }
        // E restano distinte: due aziende nella stessa cartella mescolerebbero
        // i progetti, che e il guasto da cui nasce tutto questo.
        let mut cartelle: Vec<_> = dopo
            .iter()
            .filter(|x| !x.implicita)
            .map(|x| x.cartella.clone())
            .collect();
        cartelle.sort();
        cartelle.dedup();
        assert_eq!(cartelle.len(), 2, "due aziende hanno la stessa cartella");

        // L'azienda IMPLICITA non si tocca: la sua cartella vuota e la radice,
        // ed e il motivo per cui nessun progetto esistente si e spostato.
        let implicita = dopo.iter().find(|x| x.implicita).unwrap();
        assert_eq!(implicita.cartella, "");
    }

    #[tokio::test]
    async fn uscire_invalida_il_token() {
        let (id, _d) = archivio().await;
        id.crea_utente(
            "m@soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        id.esci(&a.token).await.unwrap();
        assert!(id.valida(&a.token).await.is_none());
    }

    #[tokio::test]
    async fn cambiare_password_chiude_le_sessioni() {
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        id.cambia_password(u.id, "nuovapassword").await.unwrap();
        assert!(
            id.valida(&a.token).await.is_none(),
            "la sessione aperta con la vecchia password è sopravvissuta al cambio"
        );
        assert!(id.accedi("m@soligo.net", "nuovapassword").await.is_ok());
    }

    /// Il cambio fatto **dall'interessato** chiude le altre sessioni e tiene
    /// la propria.
    ///
    /// Senza la seconda meta, il cambio riesce e la richiesta dopo prende un
    /// 401: l'IDE mostra «sessione scaduta» un istante dopo un'operazione
    /// andata a buon fine, e nel caso del cambio **obbligato** dopo un reset
    /// l'unica azione concessa butta fuori chi la compie. Segnalato dal
    /// maintainer il 07-10-2026 e riprodotto con `curl` prima di correggerlo.
    #[tokio::test]
    async fn cambiare_la_propria_password_non_butta_fuori_chi_la_cambia() {
        let (id, _d) = archivio().await;
        id.crea_utente(
            "m@soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        let mia = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        let altrove = id.accedi("m@soligo.net", "unapassword").await.unwrap();

        id.cambia_password_propria(
            "m@soligo.net",
            "unapassword",
            "nuovapassword",
            Some(&mia.token),
        )
        .await
        .unwrap();

        let ancora = id.valida(&mia.token).await;
        assert!(
            ancora.is_some(),
            "la sessione di chi ha cambiato la password e stata chiusa dal cambio stesso"
        );
        assert!(
            !ancora.unwrap().deve_cambiare_password,
            "l'obbligo di cambio password e rimasto acceso dopo il cambio"
        );
        assert!(
            id.valida(&altrove.token).await.is_none(),
            "le ALTRE sessioni devono morire: la vecchia password poteva essere nota a qualcun altro"
        );
    }

    /// Il reset dall'amministrazione chiude **tutto**, compresa la sessione
    /// dell'interessato: li la password l'ha scelta qualcun altro.
    #[tokio::test]
    async fn reimpostare_chiude_anche_la_sessione_dell_interessato() {
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        id.reimposta_password(u.id, "provvisoria1").await.unwrap();
        assert!(id.valida(&a.token).await.is_none());
    }

    #[tokio::test]
    async fn disattivare_butta_fuori_subito() {
        let (id, _d) = archivio().await;
        // Serve un secondo amministratore perche la disattivazione sia
        // permessa: dal 07-10-2026 non ci si puo disattivare restando
        // l'ultimo. Questo test guarda la REVOCA, non quella regola.
        let u = id
            .crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let altro = id
            .crea_utente(
                "capo@soligo.net",
                "Capo",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        id.imposta_amministratore_piattaforma(altro.id, true)
            .await
            .unwrap();
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        id.disattiva(u.id).await.unwrap();
        assert!(id.valida(&a.token).await.is_none(), "revoca non arrivata");
        assert_eq!(
            id.accedi("m@soligo.net", "unapassword").await.unwrap_err(),
            Rifiuto::UtenteDisattivato
        );
    }

    #[tokio::test]
    async fn troppi_tentativi_bloccano() {
        let (id, _d) = archivio().await;
        id.crea_utente(
            "m@soligo.net",
            "Mauro",
            "unapassword",
            Ruolo::Sviluppatore,
            false,
        )
        .await
        .unwrap();
        for _ in 0..TENTATIVI_MAX {
            let _ = id.accedi("m@soligo.net", "sbagliata").await;
        }
        // Anche con la password GIUSTA: altrimenti il blocco non bloccherebbe nulla.
        match id.accedi("m@soligo.net", "unapassword").await.unwrap_err() {
            Rifiuto::Bloccato { .. } => {}
            altro => panic!("atteso blocco, ottenuto {altro:?}"),
        }
    }

    // ── Aziende ──────────────────────────────────────────────────────────

    #[tokio::test]
    async fn un_archivio_vuoto_non_crea_aziende() {
        // Nessun utente, nessuna azienda: un'installazione vergine resta
        // vergine, e l'azienda nasce col primo utente.
        let (id, _d) = archivio().await;
        assert!(id.elenca_aziende().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn il_primo_utente_e_amministratore_di_piattaforma() {
        let (id, _d) = archivio().await;
        let primo = id
            .crea_utente(
                "a@soligo.net",
                "A",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        assert!(
            primo.amministratore_piattaforma,
            "il primo non puo approvare nessuno"
        );
        let secondo = id
            .crea_utente(
                "b@soligo.net",
                "B",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        assert!(
            !secondo.amministratore_piattaforma,
            "il secondo si promuove a mano, non per nascita"
        );
    }

    #[tokio::test]
    async fn un_archivio_con_utenti_e_senza_aziende_ne_riceve_una_implicita() {
        // È il caso vero dell'installazione di sviluppo, che dopo la Fase 1 ha
        // un amministratore e nessuna azienda: alla riapertura deve trovarsi
        // l'azienda implicita, con dentro gli utenti che già c'erano.
        let dir = tempfile::tempdir().unwrap();
        let percorso = dir.path().join("identita.db");
        {
            let id = Identita::apri(&percorso).await.unwrap();
            id.crea_utente(
                "m@soligo.net",
                "Mauro",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
            // Qui l'azienda non c'è ancora: è nata prima dell'utente.
            assert!(id.elenca_aziende().await.unwrap().is_empty());
        }
        let id2 = Identita::apri(&percorso).await.unwrap();
        let aziende = id2.elenca_aziende().await.unwrap();
        assert_eq!(aziende.len(), 1, "manca l'azienda implicita");
        assert!(aziende[0].implicita);
        assert_eq!(aziende[0].stato, StatoAzienda::Approvata);
        let utenti = id2.elenca().await.unwrap();
        let appartenenze = id2.aziende_di(utenti[0].id).await.unwrap();
        assert_eq!(
            appartenenze.len(),
            1,
            "l'utente che c'era già non è stato iscritto all'azienda implicita"
        );
        assert_eq!(
            appartenenze[0].1,
            Ruolo::Amministratore,
            "il ruolo non è stato conservato"
        );
    }

    #[tokio::test]
    async fn l_azienda_implicita_si_crea_una_volta_sola() {
        let dir = tempfile::tempdir().unwrap();
        let percorso = dir.path().join("identita.db");
        {
            let id = Identita::apri(&percorso).await.unwrap();
            id.crea_utente(
                "m@soligo.net",
                "M",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        }
        for _ in 0..3 {
            let id = Identita::apri(&percorso).await.unwrap();
            assert_eq!(id.elenca_aziende().await.unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn un_installazione_non_resta_senza_amministratore_di_piattaforma() {
        // Il caso vero del 06-10-2026: l'installazione di sviluppo aveva un
        // utente creato PRIMA che la colonna esistesse, quindi con valore 0 —
        // e la console non era apribile da nessuno. Non un errore: una porta
        // murata, che si scopre solo provando.
        let dir = tempfile::tempdir().unwrap();
        let percorso = dir.path().join("identita.db");
        {
            let id = Identita::apri(&percorso).await.unwrap();
            let u = id
                .crea_utente(
                    "m@soligo.net",
                    "M",
                    "unapassword",
                    Ruolo::Amministratore,
                    false,
                )
                .await
                .unwrap();
            // Si simula lo stato di allora: il flag a zero.
            id.imposta_amministratore_piattaforma(u.id, false)
                .await
                .ok();
            let c = id.conn.lock().unwrap();
            c.execute("UPDATE utenti SET amministratore_piattaforma = 0", [])
                .unwrap();
        }
        let id2 = Identita::apri(&percorso).await.unwrap();
        let utenti = id2.elenca().await.unwrap();
        assert!(
            utenti.iter().any(|u| u.amministratore_piattaforma),
            "riaperto senza nessuno che possa amministrare: console murata"
        );
    }

    #[tokio::test]
    async fn il_giro_completo_del_reset_e_del_cambio() {
        // Il percorso vero che il maintainer ha provato il 07-10-2026:
        // l'amministratore reimposta, l'interessato entra, e deve poter
        // cambiare la password. Il cambio passava da `hmi-auth`, dove un
        // utente dell'installazione non esiste: rispondeva «not_found», che
        // l'interfaccia mostrava come «errore» — obbligato a cambiarla e
        // impossibilitato a farlo.
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "edp@pixsys.net",
                "E",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        id.reimposta_password(u.id, "dataDaAltri").await.unwrap();

        let dentro = id.accedi("edp@pixsys.net", "dataDaAltri").await.unwrap();
        assert!(dentro.utente.deve_cambiare_password);

        // Con la password attuale sbagliata non si cambia, e il motivo si legge.
        let no = id
            .cambia_password_propria("edp@pixsys.net", "sbagliata", "unasuapassword", None)
            .await;
        assert!(no.is_err());
        assert!(no.unwrap_err().to_string().contains("attuale"));

        // Con quella giusta si cambia, e l'obbligo si spegne.
        id.cambia_password_propria("edp@pixsys.net", "dataDaAltri", "unasuapassword", None)
            .await
            .unwrap();
        let ora = id.accedi("edp@pixsys.net", "unasuapassword").await.unwrap();
        assert!(
            !ora.utente.deve_cambiare_password,
            "cambiata da lui e resta l'obbligo: ora la conosce una persona sola"
        );
    }

    #[tokio::test]
    async fn il_reset_chiude_le_sessioni_e_obbliga_a_cambiarla() {
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "m@soligo.net",
                "M",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let a = id.accedi("m@soligo.net", "unapassword").await.unwrap();
        assert!(!a.utente.deve_cambiare_password);

        id.reimposta_password(u.id, "nuovapassword").await.unwrap();

        // Chi era dentro esce: un reset che lascia dentro chi era collegato
        // non è un reset, e serve proprio quando si teme che la password sia
        // nota a qualcun altro.
        assert!(
            id.valida(&a.token).await.is_none(),
            "sessione sopravvissuta al reset"
        );
        assert!(id.accedi("m@soligo.net", "unapassword").await.is_err());

        // E chi entra deve sceglierne una sua: questa la conoscono in due.
        let dopo = id.accedi("m@soligo.net", "nuovapassword").await.unwrap();
        assert!(
            dopo.utente.deve_cambiare_password,
            "password scelta da altri e non si è obbligati a cambiarla"
        );
    }

    #[tokio::test]
    async fn non_ci_si_puo_disattivare_restando_l_ultimo() {
        // Il 07-10-2026 il maintainer si e disattivato dalla console e si e
        // trovato chiuso fuori: il rifiuto esisteva su «togli il ruolo» e non
        // su «disattiva», cioe su una delle due strade per lo stesso esito.
        let (id, _d) = archivio().await;
        let solo = id
            .crea_utente(
                "m@soligo.net",
                "M",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        assert!(
            id.disattiva(solo.id).await.is_err(),
            "disattivato l'ultimo amministratore: installazione chiusa a tutti"
        );
        // Con un secondo amministratore il primo si puo disattivare.
        let due = id
            .crea_utente(
                "b@soligo.net",
                "B",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        id.imposta_amministratore_piattaforma(due.id, true)
            .await
            .unwrap();
        id.disattiva(solo.id).await.unwrap();
    }

    #[tokio::test]
    async fn un_installazione_senza_utenti_attivi_si_riapre_da_se() {
        // La rete di sicurezza sotto la guardia: se per qualunque strada non
        // resta nessun utente attivo, dall'interfaccia non si rimedia —
        // non c'e nessuno con cui accedere. Alla riapertura si riattiva.
        let dir = tempfile::tempdir().unwrap();
        let percorso = dir.path().join("identita.db");
        {
            let id = Identita::apri(&percorso).await.unwrap();
            id.crea_utente(
                "m@soligo.net",
                "M",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
            let c = id.conn.lock().unwrap();
            c.execute("UPDATE utenti SET attivo = 0", []).unwrap();
        }
        let id2 = Identita::apri(&percorso).await.unwrap();
        let utenti = id2.elenca().await.unwrap();
        assert!(
            utenti
                .iter()
                .any(|u| u.attivo && u.amministratore_piattaforma),
            "riaperto senza nessuno che possa entrare: installazione murata"
        );
    }

    #[tokio::test]
    async fn chi_amministra_gia_non_viene_sostituito() {
        let (id, _d) = archivio().await;
        let primo = id
            .crea_utente(
                "a@soligo.net",
                "A",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        id.crea_utente(
            "b@soligo.net",
            "B",
            "unapassword",
            Ruolo::Amministratore,
            false,
        )
        .await
        .unwrap();
        assert!(id
            .assicura_amministratore_piattaforma()
            .await
            .unwrap()
            .is_none());
        let utenti = id.elenca().await.unwrap();
        let quanti = utenti
            .iter()
            .filter(|u| u.amministratore_piattaforma)
            .count();
        assert_eq!(quanti, 1, "promosso qualcuno che non serviva");
        assert!(
            utenti
                .iter()
                .find(|u| u.id == primo.id)
                .unwrap()
                .amministratore_piattaforma
        );
    }

    #[test]
    fn la_cartella_di_un_azienda_e_sicura_su_un_filesystem() {
        // Quella stringa diventa una cartella sul disco di un server, e un
        // nome d'azienda puo contenere spazi, accenti, barre e punti.
        assert_eq!(Identita::cartella_da_nome("Acme S.p.A."), "acme-s-p-a");
        assert_eq!(Identita::cartella_da_nome("Società Così"), "societ-cos");
        assert_eq!(Identita::cartella_da_nome("  Beta  "), "beta");
        // Niente risalite, niente separatori, niente nomi vuoti o nascosti.
        assert_eq!(Identita::cartella_da_nome("../etc"), "etc");
        assert_eq!(Identita::cartella_da_nome("a/b"), "a-b");
        assert_eq!(Identita::cartella_da_nome("..."), "azienda");
        assert_eq!(Identita::cartella_da_nome(""), "azienda");
        assert!(!Identita::cartella_da_nome("...a...b...").starts_with('.'));
    }

    #[tokio::test]
    async fn due_nomi_diversi_non_possono_dare_la_stessa_cartella() {
        // «Acme S.p.A.» e «Acme SpA» darebbero entrambi `acme-s-p-a` e
        // `acme-spa`… ma «Acme!» e «Acme?» darebbero tutti e due `acme`, e i
        // loro progetti finirebbero mescolati sulla stessa cartella.
        let (id, _d) = archivio().await;
        let a = id.crea_azienda("Acme!").await.unwrap();
        let b = id.crea_azienda("Acme?").await.unwrap();
        assert_eq!(a.cartella, "acme");
        assert_ne!(b.cartella, a.cartella, "due aziende sulla stessa cartella");
        assert_eq!(b.cartella, "acme-2");
    }

    #[tokio::test]
    async fn l_azienda_implicita_sta_nella_radice() {
        // La sua cartella e la stringa vuota: cosi su un'installazione che
        // esisteva gia nessun progetto si sposta.
        let dir = tempfile::tempdir().unwrap();
        let percorso = dir.path().join("identita.db");
        {
            let id = Identita::apri(&percorso).await.unwrap();
            id.crea_utente(
                "m@soligo.net",
                "M",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        }
        let id2 = Identita::apri(&percorso).await.unwrap();
        let a = &id2.elenca_aziende().await.unwrap()[0];
        assert!(a.implicita);
        assert_eq!(a.cartella, "", "l'azienda implicita non sta nella radice");
    }

    #[tokio::test]
    async fn due_aziende_non_possono_chiamarsi_uguale() {
        let (id, _d) = archivio().await;
        id.crea_azienda("Acme").await.unwrap();
        assert!(
            id.crea_azienda("acme").await.is_err(),
            "nome duplicato accettato"
        );
    }

    #[tokio::test]
    async fn a_waiting_sign_up_is_reminded_once_and_can_be_refused() {
        let dir =
            std::env::temp_dir().join(format!("sws-reject-{}-{}", std::process::id(), ora_ms()));
        let id = Identita::apri(dir.join("identita.db")).await.unwrap();
        let Registrato::Codice(code) = id.registra("x@y.it", "password-lunga").await.unwrap()
        else {
            panic!("refused")
        };
        let (access, company) = id.conferma_registrazione("x@y.it", &code).await.unwrap();

        assert!(
            id.sign_ups_to_remind(0).await.unwrap().is_empty(),
            "too young"
        );
        let due = id.sign_ups_to_remind(ora_ms()).await.unwrap();
        assert_eq!(due.len(), 1);
        id.mark_reminded(vec![due[0].0], ora_ms()).await.unwrap();
        assert!(id.sign_ups_to_remind(ora_ms()).await.unwrap().is_empty());

        let gone = id.reject_sign_up(company.id).await.unwrap().unwrap();
        assert_eq!(gone.emails, vec!["x@y.it".to_string()]);
        assert_eq!(gone.folder, company.cartella);
        assert!(
            id.valida(&access.token).await.is_none(),
            "the session goes too"
        );
        assert!(matches!(
            id.registra("x@y.it", "password-lunga").await.unwrap(),
            Registrato::Codice(_) | Registrato::TroppoPresto
        ));
        assert!(id.reject_sign_up(company.id).await.unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_sign_up_is_held_until_the_approval() {
        let (id, _d) = archivio().await;
        let u = id
            .crea_utente(
                "anna@tizio.it",
                "Anna",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        // The first user of an archive is the platform administrator.
        let v = id
            .crea_utente(
                "luca@tizio.it",
                "Luca",
                "unapassword",
                Ruolo::Sviluppatore,
                false,
            )
            .await
            .unwrap();
        let a = id
            .crea_azienda_personale("luca@tizio.it", v.id, Some(3))
            .await
            .unwrap();
        assert_eq!(id.approval_hold(u.id).await.unwrap(), None);
        assert_eq!(
            id.approval_hold(v.id).await.unwrap(),
            Some(StatoAzienda::InProva)
        );
        assert_eq!(id.member_emails(a.id).await.unwrap(), vec!["luca@tizio.it"]);
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                stato: Some(StatoAzienda::Approvata),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(id.approval_hold(v.id).await.unwrap(), None);
    }

    #[tokio::test]
    async fn una_azienda_nasce_in_prova_e_si_approva() {
        let (id, _d) = archivio().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        assert_eq!(a.stato, StatoAzienda::InProva, "nasce già approvata");
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                stato: Some(StatoAzienda::Approvata),
                marchio: Some(Some("pixsys".into())),
                versione_predefinita: Some(Some("2.12.0".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let dopo = &id.elenca_aziende().await.unwrap()[0];
        assert_eq!(dopo.stato, StatoAzienda::Approvata);
        assert_eq!(dopo.marchio.as_deref(), Some("pixsys"));
        assert_eq!(dopo.versione_predefinita.as_deref(), Some("2.12.0"));
    }

    #[tokio::test]
    async fn svuotare_un_campo_e_diverso_da_non_toccarlo() {
        let (id, _d) = archivio().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                marchio: Some(Some("pixsys".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        // `None` non tocca…
        id.aggiorna_azienda(a.id, ModificaAzienda::default())
            .await
            .unwrap();
        assert_eq!(
            id.elenca_aziende().await.unwrap()[0].marchio.as_deref(),
            Some("pixsys")
        );
        // …`Some(None)` svuota.
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                marchio: Some(None),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert!(id.elenca_aziende().await.unwrap()[0].marchio.is_none());
    }

    #[test]
    fn assente_e_null_sono_due_cose_diverse() {
        // È la distinzione su cui si regge ogni PATCH parziale: mandare solo
        // lo stato non deve cancellare il marchio, e mandare `marchio: null`
        // deve cancellarlo. Con il comportamento predefinito di serde per
        // `Option<Option<T>>` le due cose coincidono, e la seconda non si può
        // esprimere affatto.
        let assente: ModificaAzienda = serde_json::from_str(r#"{"stato":"approvata"}"#).unwrap();
        assert!(
            assente.marchio.is_none(),
            "un campo assente non deve toccare nulla"
        );

        let vuoto: ModificaAzienda = serde_json::from_str(r#"{"marchio":null}"#).unwrap();
        assert_eq!(vuoto.marchio, Some(None), "`null` deve voler dire «svuota»");

        let pieno: ModificaAzienda = serde_json::from_str(r#"{"marchio":"pixsys"}"#).unwrap();
        assert_eq!(pieno.marchio, Some(Some("pixsys".into())));

        // La posta dell'azienda (schema 7) segue la stessa regola.
        let posta_vuota: ModificaAzienda = serde_json::from_str(r#"{"smtp_host":null}"#).unwrap();
        assert_eq!(posta_vuota.smtp_host, Some(None));
        let niente: ModificaAzienda = serde_json::from_str("{}").unwrap();
        assert_eq!(niente.smtp_host, None);
        assert_eq!(niente.smtp_password, None);
    }

    /// La posta dell'azienda (schema 7, 10-11-2026): si salva, si rilegge,
    /// e `null` la svuota senza toccare il resto.
    #[tokio::test]
    async fn la_posta_dell_azienda_si_salva_e_si_svuota() {
        let (id, _d) = archivio().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                smtp_host: Some(Some("mail.acme.it".into())),
                smtp_porta: Some(Some(465)),
                smtp_da: Some(Some("allarmi@acme.it".into())),
                smtp_utente: Some(Some("allarmi".into())),
                smtp_password: Some(Some("segreta".into())),
                smtp_starttls: Some(Some(false)),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let letta = |v: Vec<Azienda>| v.into_iter().find(|x| x.id == a.id).unwrap();
        let dopo = letta(id.elenca_aziende().await.unwrap());
        assert_eq!(dopo.smtp_host.as_deref(), Some("mail.acme.it"));
        assert_eq!(dopo.smtp_porta, Some(465));
        assert_eq!(dopo.smtp_da.as_deref(), Some("allarmi@acme.it"));
        assert_eq!(dopo.smtp_utente.as_deref(), Some("allarmi"));
        assert_eq!(dopo.smtp_password.as_deref(), Some("segreta"));
        assert!(dopo.smtp_password_impostata);
        assert_eq!(dopo.smtp_starttls, Some(false));

        // Una modifica vuota non tocca la posta.
        id.aggiorna_azienda(a.id, ModificaAzienda::default())
            .await
            .unwrap();
        let ancora = letta(id.elenca_aziende().await.unwrap());
        assert_eq!(ancora.smtp_host.as_deref(), Some("mail.acme.it"));

        // `Some(None)` svuota solo il campo nominato.
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                smtp_host: Some(None),
                smtp_password: Some(None),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let svuotata = letta(id.elenca_aziende().await.unwrap());
        assert_eq!(svuotata.smtp_host, None);
        assert!(!svuotata.smtp_password_impostata);
        assert_eq!(svuotata.smtp_da.as_deref(), Some("allarmi@acme.it"));
    }

    /// La password della posta dell'azienda non esce nel JSON: la console
    /// sa solo che c'e.
    #[tokio::test]
    async fn la_password_smtp_non_esce_dal_json() {
        let (id, _d) = archivio().await;
        let a = id.crea_azienda("Acme").await.unwrap();
        id.aggiorna_azienda(
            a.id,
            ModificaAzienda {
                smtp_password: Some(Some("segreta".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let a = id
            .elenca_aziende()
            .await
            .unwrap()
            .into_iter()
            .find(|x| x.id == a.id)
            .unwrap();
        let v = serde_json::to_value(&a).unwrap();
        assert!(
            v.get("smtp_password").is_none(),
            "la password e uscita: {v}"
        );
        assert_eq!(v["smtp_password_impostata"], serde_json::json!(true));
        assert!(!v.to_string().contains("segreta"));
    }

    #[tokio::test]
    async fn non_si_resta_senza_amministratori_di_piattaforma() {
        let (id, _d) = archivio().await;
        let primo = id
            .crea_utente(
                "a@soligo.net",
                "A",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        assert!(
            id.imposta_amministratore_piattaforma(primo.id, false)
                .await
                .is_err(),
            "tolto l'ultimo: nessuno potrebbe più approvare un'azienda"
        );
        let secondo = id
            .crea_utente(
                "b@soligo.net",
                "B",
                "unapassword",
                Ruolo::Amministratore,
                false,
            )
            .await
            .unwrap();
        id.imposta_amministratore_piattaforma(secondo.id, true)
            .await
            .unwrap();
        // Ora che sono due, il primo si può togliere.
        id.imposta_amministratore_piattaforma(primo.id, false)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn password_corta_rifiutata() {
        let (id, _d) = archivio().await;
        assert!(id
            .crea_utente("m@soligo.net", "Mauro", "corta", Ruolo::Sviluppatore, false)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn email_senza_chiocciola_rifiutata() {
        let (id, _d) = archivio().await;
        assert!(id
            .crea_utente("mauro", "Mauro", "unapassword", Ruolo::Sviluppatore, false)
            .await
            .is_err());
    }
}
