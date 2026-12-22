//! SQLite append-only log behind the in-memory ring buffer.
//!
//! Layout: one row per sample, indexed by (tag, ts_ms). The Historian
//! writes every sample here as well as into RAM; on startup it loads the
//! most-recent `max_per_tag` samples per tag back into RAM so the trend
//! object has data immediately after a runtime restart.
//!
//! Reads for trend queries still go to the in-memory ring (fast, no I/O
//! on the hot path). Falling back to SQLite for ranges older than the
//! ring's window is a follow-up.
//!
//! All rusqlite calls run on `tokio::task::spawn_blocking` because the
//! library is sync; the wrapper hides the boilerplate.

use hmi_core::{AlarmEvent, AlarmSeverity, TagQuality, TagValue};
use rusqlite::{params, Connection, OptionalExtension};
use std::{path::PathBuf, sync::Arc};
use tokio::{sync::Mutex, task};
use tracing::{info, warn};

use crate::Sample;

/// Quante righe toglie (o toglierebbe, in anteprima) `pulisci_storico`, e
/// quante ne restano.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EsitoPulizia {
    pub non_storicizzati: u64,
    pub ripetuti: u64,
    pub restanti: u64,
}

/// I tag con almeno un campione, in ordine alfabetico. Dal 03-10-2026 i nomi
/// stanno una volta sola in `tag_storico`: per ognuno basta una ricerca sulla
/// chiave primaria di `campioni`.
const SQL_TAG_DISTINTI: &str = "SELECT nome FROM tag_storico t \
    WHERE EXISTS (SELECT 1 FROM campioni c WHERE c.tag_id = t.id) ORDER BY nome";

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS alarm_events (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    alarm_id        TEXT    NOT NULL,
    alarm_message   TEXT    NOT NULL DEFAULT '',
    severity        TEXT    NOT NULL DEFAULT 'Warning',
    ts_activated_ms INTEGER NOT NULL,
    ts_acked_ms     INTEGER,
    ts_normalized_ms INTEGER,
    duration_s      REAL,
    acked_by        TEXT
);
CREATE INDEX IF NOT EXISTS idx_alarm_events_ts  ON alarm_events(ts_activated_ms DESC);
CREATE INDEX IF NOT EXISTS idx_alarm_events_aid ON alarm_events(alarm_id);
"#;

/// I campioni nel formato compatto (03-10-2026, piano
/// `docs/archive/2026-09-26-storico-troppo-grande.md`). Prima il nome del tag stava
/// in ogni riga — e, con `WITHOUT ROWID`, anche in ogni voce dell'indice sul
/// tempo —, il valore era JSON in testo e la qualità una parola: ~75 byte a
/// campione su CasaDemo, il 40 % nell'indice. Ora il nome sta una volta in
/// `tag_storico`, il valore ha il suo tipo e la qualità è un numero.
///
/// `valore` è dichiarato **senza tipo**: SQLite tiene ogni valore col suo
/// (intero esatto, reale, testo), e `tipo` dice come rileggerlo — un `Int`
/// oltre 2^53 resta esatto, un `Float` intero resta `Float`.
///
/// La vista `samples` rifà la forma di prima per chi legge il file a mano (e per
/// le guardie con lo stack, che lo interrogano così).
const SCHEMA_CAMPIONI: &str = r#"
CREATE TABLE IF NOT EXISTS tag_storico (
    id   INTEGER PRIMARY KEY,
    nome TEXT    NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS campioni (
    tag_id  INTEGER NOT NULL,   -- tag_storico.id
    ts_ms   INTEGER NOT NULL,
    tipo    INTEGER NOT NULL,   -- 0 bool, 1 int, 2 float, 3 testo, 4 json (array, struttura)
    valore,
    qualita INTEGER NOT NULL,   -- 0 Good, 1 Uncertain, 2 Bad
    PRIMARY KEY (tag_id, ts_ms)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS idx_campioni_ts ON campioni(ts_ms);
CREATE VIEW IF NOT EXISTS samples AS
    SELECT t.nome AS tag, c.ts_ms AS ts_ms,
           CASE c.tipo WHEN 0 THEN (CASE c.valore WHEN 0 THEN 'false' ELSE 'true' END)
                       WHEN 3 THEN json_quote(c.valore)
                       WHEN 4 THEN c.valore
                       ELSE CAST(c.valore AS TEXT) END AS value,
           CASE c.qualita WHEN 0 THEN 'Good' WHEN 1 THEN 'Uncertain' ELSE 'Bad' END AS quality
      FROM campioni c JOIN tag_storico t ON t.id = c.tag_id;
"#;

const T_BOOL: i64 = 0;
const T_INT: i64 = 1;
const T_FLOAT: i64 = 2;
const T_TESTO: i64 = 3;
const T_JSON: i64 = 4;

/// Un valore nella forma del database: (`tipo`, `valore`).
pub fn codifica(v: &TagValue) -> (i64, rusqlite::types::Value) {
    use rusqlite::types::Value as V;
    match v {
        TagValue::Bool(b) => (T_BOOL, V::Integer(*b as i64)),
        TagValue::Int(i) => (T_INT, V::Integer(*i)),
        TagValue::Float(f) => (T_FLOAT, V::Real(*f)),
        TagValue::Str(s) => (T_TESTO, V::Text(s.clone())),
        altro => (
            T_JSON,
            V::Text(serde_json::to_string(altro).unwrap_or_else(|_| "null".into())),
        ),
    }
}

/// Il contrario di [`codifica`]. Un valore illeggibile torna `Float(0.0)`, come
/// faceva il formato JSON con un JSON rotto.
pub fn decodifica(tipo: i64, v: rusqlite::types::Value) -> TagValue {
    use rusqlite::types::Value as V;
    match (tipo, v) {
        (T_BOOL, V::Integer(i)) => TagValue::Bool(i != 0),
        (T_INT, V::Integer(i)) => TagValue::Int(i),
        (T_INT, V::Real(f)) => TagValue::Int(f as i64),
        (T_FLOAT, V::Real(f)) => TagValue::Float(f),
        (T_FLOAT, V::Integer(i)) => TagValue::Float(i as f64),
        (T_TESTO, V::Text(s)) => TagValue::Str(s),
        (T_JSON, V::Text(s)) => serde_json::from_str(&s).unwrap_or(TagValue::Float(0.0)),
        _ => TagValue::Float(0.0),
    }
}

pub fn qualita_num(q: &TagQuality) -> i64 {
    match q {
        TagQuality::Good => 0,
        TagQuality::Uncertain => 1,
        TagQuality::Bad => 2,
    }
}

pub fn qualita_da(n: i64) -> TagQuality {
    match n {
        0 => TagQuality::Good,
        2 => TagQuality::Bad,
        _ => TagQuality::Uncertain,
    }
}

/// Un campione da una riga `(ts_ms, tipo, valore, qualita)`.
fn campione(r: &rusqlite::Row<'_>) -> rusqlite::Result<Sample> {
    Ok(Sample {
        ts_ms: r.get::<_, i64>(0)? as u64,
        value: decodifica(r.get(1)?, r.get(2)?),
        quality: qualita_da(r.get(3)?),
    })
}

/// L'id di un tag, creandolo se è nuovo.
fn id_tag(c: &Connection, nome: &str) -> rusqlite::Result<i64> {
    c.prepare_cached("INSERT OR IGNORE INTO tag_storico(nome) VALUES (?1)")?
        .execute(params![nome])?;
    c.prepare_cached("SELECT id FROM tag_storico WHERE nome = ?1")?
        .query_row(params![nome], |r| r.get(0))
}

/// Prepara la migrazione dal formato di prima (la **tabella** `samples`), con
/// sole operazioni istantanee: rinomina la tabella vecchia in `samples_vecchi`,
/// crea quelle nuove e registra i nomi dei tag. Le righe le sposta poi
/// [`migra_a_lotti`] in sottofondo. Torna `true` se ci sono righe da spostare
/// (anche da una migrazione interrotta).
///
/// Perché non tutto subito (03-10-2026, collaudo sul TC620): il runtime apre il
/// progetto **prima** di mettersi in ascolto, e systemd (`Notify=healthy`) dà 90 s
/// all'avvio. 1,3 milioni di righe hanno chiesto 85 s: un po' di più e systemd
/// avrebbe fermato il runtime a metà, la transazione sarebbe tornata indietro, e
/// il giro dopo sarebbe ripartito da capo — per sempre.
fn prepara_migrazione(c: &mut Connection) -> rusqlite::Result<bool> {
    let tabella = |c: &Connection, nome: &str| -> rusqlite::Result<bool> {
        c.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1")?
            .exists(params![nome])
    };
    if tabella(c, "samples")? {
        let tx = c.transaction()?;
        // L'indice sul tempo serviva alla tabella vecchia; senza, i DELETE dei
        // lotti costano la metà.
        tx.execute_batch(
            "DROP INDEX IF EXISTS idx_samples_ts; ALTER TABLE samples RENAME TO samples_vecchi;",
        )?;
        tx.commit()?;
    }
    c.execute_batch(SCHEMA_CAMPIONI)?;
    if !tabella(c, "samples_vecchi")? {
        return Ok(false);
    }
    c.execute(
        "INSERT OR IGNORE INTO tag_storico(nome)
         WITH RECURSIVE t(tag) AS (
             SELECT min(tag) FROM samples_vecchi
             UNION ALL
             SELECT (SELECT min(tag) FROM samples_vecchi WHERE tag > t.tag) FROM t WHERE t.tag IS NOT NULL
         ) SELECT tag FROM t WHERE tag IS NOT NULL",
        [],
    )?;
    Ok(true)
}

/// What [`SqliteStore::apply_tag_renames`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagRenameOutcome {
    /// Entries applied (or marked) now.
    pub applied: usize,
    /// The migration from the old format runs: no entry was applied.
    pub deferred: bool,
}

/// The body of [`SqliteStore::apply_tag_renames`], on an open connection.
fn apply_tag_renames_on(
    c: &mut Connection,
    renames: &[hmi_core::project::TagRename],
) -> anyhow::Result<TagRenameOutcome> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS tag_renames_applied (
             id         TEXT    PRIMARY KEY,
             applied_ms INTEGER NOT NULL
         );",
    )?;
    let legacy = c
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'samples_vecchi'")?
        .exists([])?;
    if legacy {
        return Ok(TagRenameOutcome {
            applied: 0,
            deferred: true,
        });
    }
    let now = hmi_core::now_ms() as i64;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut applied = 0;
    for r in renames {
        let done = tx
            .prepare_cached("SELECT 1 FROM tag_renames_applied WHERE id = ?1")?
            .exists(params![r.id])?;
        if done {
            continue;
        }
        let id_of = |name: &str| -> rusqlite::Result<Option<i64>> {
            tx.prepare_cached("SELECT id FROM tag_storico WHERE nome = ?1")?
                .query_row(params![name], |row| row.get(0))
                .optional()
        };
        if r.from != r.to {
            if let Some(from_id) = id_of(&r.from)? {
                match id_of(&r.to)? {
                    None => {
                        tx.execute(
                            "UPDATE tag_storico SET nome = ?1 WHERE id = ?2",
                            params![r.to, from_id],
                        )?;
                    }
                    Some(to_id) => {
                        tx.execute(
                            "INSERT OR IGNORE INTO campioni (tag_id, ts_ms, tipo, valore, qualita)
                             SELECT ?1, ts_ms, tipo, valore, qualita FROM campioni WHERE tag_id = ?2",
                            params![to_id, from_id],
                        )?;
                        tx.execute("DELETE FROM campioni WHERE tag_id = ?1", params![from_id])?;
                        tx.execute("DELETE FROM tag_storico WHERE id = ?1", params![from_id])?;
                    }
                }
            }
        }
        tx.execute(
            "INSERT INTO tag_renames_applied (id, applied_ms) VALUES (?1, ?2)",
            params![r.id, now],
        )?;
        applied += 1;
    }
    tx.commit()?;
    Ok(TagRenameOutcome {
        applied,
        deferred: false,
    })
}

/// Quante righe sposta ogni transazione di [`migra_a_lotti`]: poche abbastanza
/// da tenere il lock di scrittura per poco (le registrazioni dal vivo aspettano
/// col `busy_timeout`), abbastanza da finire in fretta.
const LOTTO: i64 = 5_000;

/// Quante volte [`migra_a_lotti`] riparte dopo un errore prima di lasciar
/// perdere fino alla prossima apertura.
const TENTATIVI_MIGRAZIONE: u32 = 12;

/// Sposta le righe da `samples_vecchi` a `campioni`, un lotto per transazione,
/// in ordine di chiave: un lotto finito resta finito anche se il processo si
/// ferma, e alla prossima apertura si riparte da lì. Il valore si converte in
/// Rust, col parser della lettura di prima: la conversione SQL da testo a reale
/// sbaglia l'ultima cifra su alcuni valori (54.108249059935716 contro
/// 54.10824905993571, sulla copia di CasaDemo). `INSERT OR IGNORE`: se nel
/// frattempo la registrazione dal vivo ha scritto la stessa chiave, vince lei.
/// Alla fine toglie la tabella vecchia e compatta.
pub fn migra_a_lotti(path: &std::path::Path) -> rusqlite::Result<u64> {
    let mut c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(60))?;
    let prima = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut ids: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let mut totale = 0u64;
    loop {
        // IMMEDIATE: il lock di scrittura si prende all'inizio, e lì il
        // `busy_timeout` aspetta. Con una transazione differita (lettura, poi
        // scrittura) SQLite in WAL rifiuta il passaggio a scrittura **subito**
        // se nel frattempo la registrazione dal vivo ha scritto — «database is
        // locked» 50 ms dopo l'avvio, visto sul TC620 il 03-10-2026.
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut righe: Vec<(String, i64, TagValue, i64)> = Vec::new();
        {
            let mut leggi = tx.prepare_cached(
                "SELECT tag, ts_ms, value, quality FROM samples_vecchi ORDER BY tag, ts_ms LIMIT ?1",
            )?;
            let mut rs = leggi.query(params![LOTTO])?;
            while let Some(r) = rs.next()? {
                // Il valore era JSON in testo; i database di prova delle guardie
                // lo scrivono come numero. Un JSON rotto resta testo.
                let valore = match r.get_ref(2)? {
                    rusqlite::types::ValueRef::Text(t) => {
                        let t = String::from_utf8_lossy(t);
                        serde_json::from_str::<TagValue>(&t)
                            .unwrap_or_else(|_| TagValue::Str(t.into_owned()))
                    }
                    rusqlite::types::ValueRef::Integer(i) => TagValue::Int(i),
                    rusqlite::types::ValueRef::Real(f) => TagValue::Float(f),
                    _ => TagValue::Float(0.0),
                };
                let qualita = match r.get_ref(3)? {
                    rusqlite::types::ValueRef::Text(b"Bad") => 2,
                    rusqlite::types::ValueRef::Text(b"Uncertain") => 1,
                    _ => 0,
                };
                righe.push((r.get(0)?, r.get(1)?, valore, qualita));
            }
        }
        let Some((ultimo_tag, ultimo_ts, _, _)) = righe.last().cloned() else {
            tx.commit()?;
            break;
        };
        {
            let mut scrivi = tx.prepare_cached(
                "INSERT OR IGNORE INTO campioni (tag_id, ts_ms, tipo, valore, qualita) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (tag, ts, valore, qualita) in &righe {
                let id = match ids.get(tag) {
                    Some(id) => *id,
                    None => {
                        let id = id_tag(&tx, tag)?;
                        ids.insert(tag.clone(), id);
                        id
                    }
                };
                let (tipo, v) = codifica(valore);
                scrivi.execute(params![id, ts, tipo, v, qualita])?;
            }
        }
        tx.execute(
            "DELETE FROM samples_vecchi WHERE (tag, ts_ms) <= (?1, ?2)",
            params![ultimo_tag, ultimo_ts],
        )?;
        tx.commit()?;
        totale += righe.len() as u64;
    }
    c.execute_batch("DROP TABLE samples_vecchi;")?;
    // Lo spazio si recupera solo con un VACUUM. Se non riesce (disco pieno, o
    // la registrazione tiene il lock troppo a lungo) lo storico è comunque nel
    // formato nuovo, e «Compatta» lo farà dopo.
    if let Err(e) = c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);") {
        warn!(path = %path.display(), "historian: VACUUM dopo la migrazione non riuscito: {e}");
    }
    let dopo = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    info!(path = %path.display(), righe = totale, prima, dopo, "historian: storico portato al formato compatto");
    Ok(totale)
}

/// La prima migrazione di questo crate (25-09-2026): fino ad allora lo schema
/// cresceva solo con `CREATE … IF NOT EXISTS`, che su una tabella esistente
/// non aggiunge colonne.
///
/// - `interrotto`: la riga è stata chiusa senza che l'allarme finisse il suo
///   giro (runtime spento o caduto, allarmi ricaricati).
/// - l'indice `(alarm_id, ts_activated_ms)`: la chiave con cui la riga si
///   aggiorna a ogni transizione. **Non** `UNIQUE`: se un database vecchio
///   avesse due righe con la stessa chiave, la creazione fallirebbe e il
///   progetto non si aprirebbe più.
fn migra_allarmi(c: &Connection) -> rusqlite::Result<()> {
    let ha_colonna = c
        .prepare("SELECT 1 FROM pragma_table_info('alarm_events') WHERE name = 'interrotto'")?
        .exists([])?;
    if !ha_colonna {
        c.execute_batch(
            "ALTER TABLE alarm_events ADD COLUMN interrotto INTEGER NOT NULL DEFAULT 0;",
        )?;
    }
    // `suppressed` (17-12-2026): the row closed because the alarm was
    // suppressed by design (inhibit condition true) while it was active.
    let has_suppressed = c
        .prepare("SELECT 1 FROM pragma_table_info('alarm_events') WHERE name = 'suppressed'")?
        .exists([])?;
    if !has_suppressed {
        c.execute_batch(
            "ALTER TABLE alarm_events ADD COLUMN suppressed INTEGER NOT NULL DEFAULT 0;",
        )?;
    }
    // `shelved` (18-12-2026): the row closed because an operator shelved
    // the alarm (ISA-18.2). It needs no acknowledgement.
    let has_shelved = c
        .prepare("SELECT 1 FROM pragma_table_info('alarm_events') WHERE name = 'shelved'")?
        .exists([])?;
    if !has_shelved {
        c.execute_batch("ALTER TABLE alarm_events ADD COLUMN shelved INTEGER NOT NULL DEFAULT 0;")?;
    }
    c.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_alarm_events_key ON alarm_events(alarm_id, ts_activated_ms);",
    )
}

/// Scrive la riga di uno scatto: aggiorna quella con la stessa chiave, o la
/// aggiunge. In transazione, così una lettura non vede mai mezza operazione.
fn scrivi_riga(c: &Connection, ev: &AlarmEvent) -> rusqlite::Result<()> {
    let tx = c.unchecked_transaction()?;
    let sev = format!("{:?}", ev.severity);
    let ts_act = ev.ts_activated_ms as i64;
    let ts_ack = ev.ts_acked_ms.map(|v| v as i64);
    let ts_norm = ev.ts_normalized_ms.map(|v| v as i64);
    let toccate = tx.execute(
        "UPDATE alarm_events SET alarm_message = ?3, severity = ?4, ts_acked_ms = ?5,                 ts_normalized_ms = ?6, duration_s = ?7, acked_by = ?8, interrotto = ?9, suppressed = ?10, shelved = ?11           WHERE alarm_id = ?1 AND ts_activated_ms = ?2",
        params![ev.alarm_id, ts_act, ev.alarm_message, sev, ts_ack, ts_norm, ev.duration_s, ev.acked_by, ev.interrotto, ev.suppressed, ev.shelved],
    )?;
    if toccate == 0 {
        tx.execute(
            "INSERT INTO alarm_events              (alarm_id, alarm_message, severity, ts_activated_ms, ts_acked_ms, ts_normalized_ms, duration_s, acked_by, interrotto, suppressed, shelved)              VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![ev.alarm_id, ev.alarm_message, sev, ts_act, ts_ack, ts_norm, ev.duration_s, ev.acked_by, ev.interrotto, ev.suppressed, ev.shelved],
        )?;
    }
    tx.commit()
}

/// Copia coerente di un database SQLite **da un'altra connessione** (03-10-2026,
/// l'istantanea prima di un aggiornamento): `VACUUM INTO` da una connessione di
/// sola lettura vede un'istantanea del file, WAL compreso, anche mentre il
/// runtime ci scrive — una copia dei byte di `db`+`-wal` presa a metà di una
/// scrittura può non riaprirsi. Il risultato è un solo file, già compattato.
/// Sincrona: chi la chiama sta già su un thread bloccante.
pub fn copia_coerente(sorgente: &std::path::Path, dest: &std::path::Path) -> rusqlite::Result<()> {
    let c = Connection::open_with_flags(sorgente, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    c.busy_timeout(std::time::Duration::from_secs(10))?;
    c.execute(
        "VACUUM INTO ?1",
        params![dest.to_string_lossy().into_owned()],
    )?;
    Ok(())
}

/// Ogni quanto la coda si svuota sul disco (27-10-2026).
///
/// Dieci secondi è la scelta del maintainer, e si appoggia a un fatto
/// dell'impianto: **le macchine hanno un UPS** che, mancando la corrente,
/// avvia lo spegnimento ordinato. Quindi la finestra che conta non è «quanto
/// si perde se si stacca la spina» ma «quanto si perde se il processo muore
/// di colpo», e per quella dieci secondi vanno bene. Lo spegnimento ordinato
/// la coda la svuota (`svuota`), quindi non perde niente.
const INTERVALLO_SVUOTAMENTO: std::time::Duration = std::time::Duration::from_secs(10);

/// Oltre questi campioni in attesa non si aspetta il timer. Serve a tenere a
/// bada la memoria su un impianto veloce, non a ridurre la finestra: a 153
/// campioni al secondo — la misura del WP630 — dieci secondi ne fanno circa
/// millecinquecento, quindi di norma vince il timer.
const MASSIMO_IN_CODA: usize = 5_000;

/// I campioni che aspettano di essere scritti, e la sveglia per chi li scrive.
#[derive(Default)]
struct CodaScrittura {
    campioni: std::sync::Mutex<Vec<(String, Sample)>>,
    sveglia: tokio::sync::Notify,
}

/// Thin async wrapper around a single SQLite connection.
/// The PoC uses one connection serialised by a tokio Mutex — write rate is
/// low enough (one record per tag update) that contention is not a concern.
#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
    /// Vero finché la migrazione dal formato di prima gira in sottofondo
    /// ([`migra_a_lotti`]): intanto il passato si vede solo in parte.
    migrazione: Arc<std::sync::atomic::AtomicBool>,
    /// I campioni in attesa: `append` li accoda, un lavoratore li scrive tutti
    /// insieme in una transazione sola (27-10-2026).
    coda: Arc<CodaScrittura>,
}

/// (campioni, primo ts, ultimo ts, byte su disco… — vedi `stats`): il tipo grezzo
/// che il thread bloccante restituisce prima di diventare `DatastoreStats`.
type StatsGrezze = (u64, Option<u64>, Option<u64>, Option<u64>, u64);

/// Il lavoratore che svuota la coda: a ogni [`INTERVALLO_SVUOTAMENTO`], o
/// appena la coda si riempie.
///
/// Tiene riferimenti **deboli** alla connessione e alla coda: non è lui a
/// tenere vivo lo store. Quando il progetto si chiude e nessuno usa più lo
/// store, al giro dopo non riesce più a risalire alla connessione e finisce.
/// Perciò chi chiude sul serio — lo spegnimento, il cambio di progetto —
/// chiama `svuota` e non si affida a questo giro.
fn avvia_svuotamento(conn: &Arc<Mutex<Connection>>, coda: &Arc<CodaScrittura>) {
    let conn_debole = Arc::downgrade(conn);
    let coda_debole = Arc::downgrade(coda);
    // Un thread suo, con priorità bassa (27-10-2026): scrivere lo storico può
    // aspettare, e da qui in poi in `htop` si chiama `sws-storico` invece di
    // essere uno dei `tokio-rt-worker` in fila.
    let motore = hmi_core::motori::motore("hmi-storico", hmi_core::motori::GENTILEZZA_FONDO);
    motore.spawn(async move {
        loop {
            let Some(coda) = coda_debole.upgrade() else {
                break;
            };
            tokio::select! {
                _ = tokio::time::sleep(INTERVALLO_SVUOTAMENTO) => {}
                _ = coda.sveglia.notified() => {}
            }
            let Some(conn) = conn_debole.upgrade() else {
                break;
            };
            svuota_coda(&conn, &coda).await;
        }
    });
}

/// Scrive in **una** transazione tutto quello che c'è in coda, e torna quanti
/// campioni ha scritto. Se la scrittura fallisce quel lotto è perso: è la
/// stessa scelta di prima («best-effort»), perché un disco pieno per un
/// momento non deve fermare il flusso dei tag — solo che ora si perde un lotto
/// invece di un campione, e il log lo dice.
async fn svuota_coda(conn: &Arc<Mutex<Connection>>, coda: &Arc<CodaScrittura>) -> usize {
    let lotto: Vec<(String, Sample)> = {
        let mut q = coda.campioni.lock().unwrap_or_else(|e| e.into_inner());
        if q.is_empty() {
            return 0;
        }
        std::mem::take(&mut *q)
    };
    let quanti = lotto.len();
    let conn = conn.clone();
    let t0 = std::time::Instant::now();
    let res = task::spawn_blocking(move || -> rusqlite::Result<()> {
        let attesa = std::time::Instant::now();
        let mut c = conn.blocking_lock();
        // The wait for the shared connection (plan
        // docs/archive/2026-11-28-sigkill-allo-stop.md): at shutdown the runtime
        // stops here past podman's 10 s. A wait over 1 s says who is slow.
        let attesa = attesa.elapsed();
        if attesa > std::time::Duration::from_secs(1) {
            warn!(
                campioni = quanti,
                attesa_ms = attesa.as_millis() as u64,
                "historian: the write waited for the sqlite connection"
            );
        }
        let tx = c.transaction()?;
        {
            let mut ins = tx.prepare_cached(
                "INSERT OR REPLACE INTO campioni (tag_id, ts_ms, tipo, valore, qualita) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            // L'id si cerca una volta per nome, non una per campione: in un
            // lotto da dieci secondi lo stesso tag torna decine di volte, e
            // `id_tag` è due interrogazioni.
            let mut id_di: std::collections::HashMap<&str, i64> = std::collections::HashMap::new();
            for (tag, s) in &lotto {
                let id = match id_di.get(tag.as_str()) {
                    Some(id) => *id,
                    None => {
                        let id = id_tag(&tx, tag)?;
                        id_di.insert(tag.as_str(), id);
                        id
                    }
                };
                let (tipo, valore) = codifica(&s.value);
                ins.execute(params![id, s.ts_ms as i64, tipo, valore, qualita_num(&s.quality)])?;
            }
        }
        tx.commit()?;
        Ok(())
    })
    .await;
    match res {
        Ok(Ok(())) => {
            hmi_core::prestazioni::registra("storico.scrittura", t0.elapsed());
            quanti
        }
        Ok(Err(e)) => {
            warn!(
                campioni = quanti,
                "historian: lotto non scritto su sqlite: {e}"
            );
            0
        }
        Err(e) => {
            warn!(
                campioni = quanti,
                "historian: lo scrittore sqlite e' morto: {e}"
            );
            0
        }
    }
}

impl SqliteStore {
    /// Open (creating if absent) a SQLite db at `path` and prepare the schema.
    pub async fn open(path: impl Into<PathBuf>) -> anyhow::Result<Self> {
        let path = path.into();
        let path_for_open = path.clone();
        let conn = task::spawn_blocking(move || -> anyhow::Result<(Connection, bool)> {
            if let Some(parent) = path_for_open.parent() {
                std::fs::create_dir_all(parent).ok();
            }
            let mut c = Connection::open(&path_for_open)?;
            // WAL mode keeps reads (restore) unblocked by writes (recording).
            c.pragma_update(None, "journal_mode", "WAL")?;
            c.pragma_update(None, "synchronous", "NORMAL")?;
            // Durante la migrazione in sottofondo due connessioni scrivono: chi
            // trova il lock preso aspetta invece di perdere il campione.
            c.busy_timeout(std::time::Duration::from_secs(5))?;
            c.execute_batch(SCHEMA)?;
            migra_allarmi(&c)?;
            let da_migrare = prepara_migrazione(&mut c)?;
            Ok((c, da_migrare))
        })
        .await??;
        let (conn, da_migrare) = conn;
        let migrazione = Arc::new(std::sync::atomic::AtomicBool::new(da_migrare));
        if da_migrare {
            info!(path = %path.display(), "historian: storico nel formato di prima, lo converto in sottofondo");
            let p = path.clone();
            let flag = migrazione.clone();
            std::thread::Builder::new()
                .name("hmi-migrazione".into())
                .spawn(move || {
                    // Un lotto che fallisce (lock conteso troppo a lungo, disco
                    // pieno per un momento) non ferma la migrazione fino al
                    // prossimo avvio: si riprova, e ogni lotto già fatto resta fatto.
                    for tentativo in 1..=TENTATIVI_MIGRAZIONE {
                        match migra_a_lotti(&p) {
                            Ok(_) => break,
                            Err(e) if tentativo < TENTATIVI_MIGRAZIONE => {
                                warn!(path = %p.display(), tentativo, "historian: migrazione fermata, riprovo fra 5 s: {e}");
                                std::thread::sleep(std::time::Duration::from_secs(5));
                            }
                            Err(e) => {
                                warn!(path = %p.display(), "historian: migrazione interrotta, riprende alla prossima apertura: {e}");
                            }
                        }
                    }
                    flag.store(false, std::sync::atomic::Ordering::SeqCst);
                })
                .ok();
        }
        info!(path = %path.display(), "historian: SQLite store opened");
        let conn = Arc::new(Mutex::new(conn));
        let coda = Arc::new(CodaScrittura::default());
        avvia_svuotamento(&conn, &coda);
        Ok(Self {
            conn,
            path,
            migrazione,
            coda,
        })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// La migrazione dal formato di prima gira ancora in sottofondo.
    pub fn migrazione_in_corso(&self) -> bool {
        self.migrazione.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Aspetta che la migrazione in sottofondo finisca (test e strumenti).
    pub async fn attendi_migrazione(&self) {
        while self.migrazione_in_corso() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }

    /// Append one sample. Best-effort: errors are logged, not propagated, so
    /// a transient disk hiccup never breaks the live tag stream.
    /// Mette un campione **in coda**. Scrive chi svuota, non chi accoda.
    ///
    /// Prima qui c'era una `spawn_blocking` per campione, che prendeva il lock
    /// sull'unica connessione e faceva una `INSERT` in transazione implicita:
    /// a 153 campioni al secondo (misurati sul WP630 il 27-10-2026) erano 153
    /// transazioni al secondo, e quindici thread del pool bloccante nati solo
    /// per stare in fila sullo stesso lucchetto.
    pub async fn append(&self, tag: &str, sample: &Sample) {
        let pieno = {
            let mut q = self.coda.campioni.lock().unwrap_or_else(|e| e.into_inner());
            q.push((tag.to_string(), sample.clone()));
            q.len() >= MASSIMO_IN_CODA
        };
        if pieno {
            self.coda.sveglia.notify_one();
        }
    }

    /// Scrive subito quello che c'è in coda, e aspetta che sia sul disco.
    /// La chiama lo spegnimento ordinato e il cambio di progetto: sono i due
    /// momenti in cui la coda non deve sopravvivere a chi la teneva.
    pub async fn svuota(&self) -> usize {
        svuota_coda(&self.conn, &self.coda).await
    }

    /// Quanti campioni aspettano: serve alle prove e alla diagnosi.
    pub fn in_coda(&self) -> usize {
        self.coda
            .campioni
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    /// Load up to `limit` most-recent samples per tag from SQLite.
    /// Returns a map `tag → samples` (chronological order within each).
    pub async fn restore_recent(&self, limit: usize) -> anyhow::Result<Vec<(String, Vec<Sample>)>> {
        let conn = self.conn.clone();
        let out = task::spawn_blocking(move || -> rusqlite::Result<Vec<(String, Vec<Sample>)>> {
            let c = conn.blocking_lock();
            let mut tags: Vec<(i64, String)> = Vec::new();
            {
                let mut stmt = c.prepare(
                    "SELECT id, nome FROM tag_storico t WHERE EXISTS (SELECT 1 FROM campioni c WHERE c.tag_id = t.id) ORDER BY nome",
                )?;
                for r in stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
                    tags.push(r?);
                }
            }
            let mut out: Vec<(String, Vec<Sample>)> = Vec::with_capacity(tags.len());
            let mut stmt = c.prepare(
                "SELECT ts_ms, tipo, valore, qualita FROM campioni WHERE tag_id = ?1 ORDER BY ts_ms DESC LIMIT ?2",
            )?;
            for (id, nome) in tags {
                let mut samples: Vec<Sample> =
                    stmt.query_map(params![id, limit as i64], campione)?.collect::<rusqlite::Result<_>>()?;
                // Restore chronological order (we fetched DESC for the LIMIT)
                samples.reverse();
                out.push((nome, samples));
            }
            Ok(out)
        })
        .await??;
        Ok(out)
    }

    /// Fetch all samples for a tag in `[from_ms, to_ms]` (inclusive),
    /// ordered chronologically. Used by `Historian::query` as a fallback
    /// for ranges older than the in-memory ring.
    /// L'ultimo campione di `tag` **prima** di `ts_ms` — l'ancoraggio di un
    /// trend su un valore fermo (1-10-2026). `None` se non ce n'è.
    pub async fn last_before(&self, tag: &str, ts_ms: u64) -> Option<Sample> {
        let conn = self.conn.clone();
        let tag = tag.to_string();
        task::spawn_blocking(move || -> Option<Sample> {
            let c = conn.blocking_lock();
            c.query_row(
                "SELECT c.ts_ms, c.tipo, c.valore, c.qualita FROM campioni c JOIN tag_storico t ON t.id = c.tag_id
                  WHERE t.nome = ?1 AND c.ts_ms < ?2 ORDER BY c.ts_ms DESC LIMIT 1",
                params![tag, ts_ms as i64],
                campione,
            )
            .ok()
        })
        .await
        .ok()
        .flatten()
    }

    pub async fn query_range(&self, tag: &str, from_ms: u64, to_ms: u64) -> Vec<Sample> {
        let conn = self.conn.clone();
        let tag = tag.to_string();
        let res = task::spawn_blocking(move || -> rusqlite::Result<Vec<Sample>> {
            let c = conn.blocking_lock();
            let mut stmt = c.prepare(
                "SELECT c.ts_ms, c.tipo, c.valore, c.qualita FROM campioni c JOIN tag_storico t ON t.id = c.tag_id
                  WHERE t.nome = ?1 AND c.ts_ms >= ?2 AND c.ts_ms <= ?3
                  ORDER BY c.ts_ms ASC",
            )?;
            let v = stmt.query_map(params![tag, from_ms as i64, to_ms as i64], campione)?.collect();
            v
        })
        .await;
        match res {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                warn!("historian: query_range db error: {e}");
                vec![]
            }
            Err(e) => {
                warn!("historian: query_range task panicked: {e}");
                vec![]
            }
        }
    }

    /// Delete all samples older than `cutoff_ms`.
    /// Returns the number of rows deleted.
    pub async fn prune_older_than_ms(&self, cutoff_ms: u64) -> anyhow::Result<usize> {
        let conn = self.conn.clone();
        let n = task::spawn_blocking(move || -> rusqlite::Result<usize> {
            let c = conn.blocking_lock();
            c.execute(
                "DELETE FROM campioni WHERE ts_ms < ?1",
                params![cutoff_ms as i64],
            )
        })
        .await??;
        Ok(n)
    }

    /// Per ogni tag: `(righe, righe più vecchie di cutoff_ms)` — il materiale
    /// dell'anteprima della ritenzione (`ritenzione::conta`).
    pub async fn righe_per_tag(&self, cutoff_ms: u64) -> anyhow::Result<Vec<(u64, u64)>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<(u64, u64)>> {
            let c = conn.blocking_lock();
            // Due conteggi per tag sulla chiave primaria (tag_id, ts_ms) invece di una
            // scansione con GROUP BY: misurato su 6 milioni di righe, 0,58 s contro 0,86 s
            // (20-10-2026). Conta, perché finché conta la connessione è occupata.
            let mut stmt = c.prepare(
                "SELECT (SELECT COUNT(*) FROM campioni WHERE tag_id = t.id),
                        (SELECT COUNT(*) FROM campioni WHERE tag_id = t.id AND ts_ms < ?1)
                 FROM tag_storico t",
            )?;
            let rows = stmt.query_map(params![cutoff_ms as i64], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await?
    }

    /// Sample count across all tags (mostly for /metrics later).
    pub async fn total_samples(&self) -> anyhow::Result<i64> {
        let conn = self.conn.clone();
        let n = task::spawn_blocking(move || -> rusqlite::Result<i64> {
            let c = conn.blocking_lock();
            c.query_row("SELECT COUNT(*) FROM campioni", [], |r| r.get(0))
                .optional()
                .map(|v| v.unwrap_or(0))
        })
        .await??;
        Ok(n)
    }

    /// Aggregate stats: (sample_count, oldest_ms, newest_ms, size_bytes, tag_count).
    pub async fn full_stats(&self) -> anyhow::Result<StatsGrezze> {
        let conn = self.conn.clone();
        let path = self.path.clone();
        task::spawn_blocking(move || -> anyhow::Result<StatsGrezze> {
            let c = conn.blocking_lock();
            let sample_count: i64 = c
                .query_row("SELECT COUNT(*) FROM campioni", [], |r| r.get(0))
                .optional()?
                .unwrap_or(0);
            let oldest_ms: Option<i64> = c
                .query_row("SELECT MIN(ts_ms) FROM campioni", [], |r| r.get(0))
                .optional()?
                .flatten();
            let newest_ms: Option<i64> = c
                .query_row("SELECT MAX(ts_ms) FROM campioni", [], |r| r.get(0))
                .optional()?
                .flatten();
            let tag_count: i64 = c
                .query_row(
                    &format!("SELECT COUNT(*) FROM ({SQL_TAG_DISTINTI})"),
                    [],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            let size_bytes = std::fs::metadata(&path).ok().map(|m| m.len());
            Ok((
                sample_count as u64,
                oldest_ms.map(|v| v as u64),
                newest_ms.map(|v| v as u64),
                size_bytes,
                tag_count as u64,
            ))
        })
        .await?
    }

    // ── Alarm event journal ───────────────────────────────────────────────────

    /// Scrive la riga di uno scatto (upsert per `alarm_id` + `ts_activated_ms`).
    ///
    /// Dal 25-09-2026 la riga nasce allo scatto e si riscrive a ogni
    /// transizione; prima si scriveva una volta sola, a evento completo.
    pub async fn upsert_alarm_event(&self, ev: &AlarmEvent) {
        let conn = self.conn.clone();
        let ev = ev.clone();
        let res = task::spawn_blocking(move || -> rusqlite::Result<()> {
            let c = conn.blocking_lock();
            scrivi_riga(&c, &ev)
        })
        .await;
        match res {
            Ok(Ok(())) => {}
            Ok(Err(e)) => warn!("historian: alarm_event upsert failed: {e}"),
            Err(e) => warn!("historian: alarm_event task panicked: {e}"),
        }
    }

    /// Chiude come interrotte le righe rimaste aperte (senza rientro o senza
    /// conferma) da un giro precedente: runtime spento o caduto. Si chiama
    /// quando il progetto aggancia lo store, prima che gli allarmi valutino.
    /// Restituisce quante ne ha chiuse.
    ///
    /// `vive` sono gli scatti (id, istante di scatto) che gli allarmi hanno
    /// ripreso dal giro prima — ricarica o deploy dello stesso progetto,
    /// 26-09-2026: quelle righe sono ancora aperte perché l'allarme è ancora
    /// in corso, non perché qualcosa si è interrotto, e vanno lasciate stare.
    pub async fn chiudi_eventi_interrotti(&self, ora_ms: u64, vive: &[(String, u64)]) -> usize {
        let conn = self.conn.clone();
        let ora = ora_ms as i64;
        let vive: Vec<(String, i64)> = vive
            .iter()
            .map(|(id, ts)| (id.clone(), *ts as i64))
            .collect();
        let res = task::spawn_blocking(move || -> rusqlite::Result<usize> {
            let mut c = conn.blocking_lock();
            let tx = c.transaction()?;
            tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS righe_vive (alarm_id TEXT, ts INTEGER); DELETE FROM righe_vive;")?;
            for (id, ts) in &vive {
                tx.execute("INSERT INTO righe_vive VALUES (?1, ?2)", params![id, ts])?;
            }
            let n = tx.execute(
                "UPDATE alarm_events                     SET interrotto = 1,                         duration_s = COALESCE(duration_s, (?1 - ts_activated_ms) / 1000.0),                         ts_normalized_ms = COALESCE(ts_normalized_ms, ?1)                   WHERE interrotto = 0 AND suppressed = 0 AND shelved = 0 AND (ts_normalized_ms IS NULL OR ts_acked_ms IS NULL)                     AND NOT EXISTS (SELECT 1 FROM righe_vive v                                      WHERE v.alarm_id = alarm_events.alarm_id                                        AND v.ts = alarm_events.ts_activated_ms)",
                params![ora],
            )?;
            tx.execute_batch("DELETE FROM righe_vive;")?;
            tx.commit()?;
            Ok(n)
        })
        .await;
        match res {
            Ok(Ok(n)) => n,
            Ok(Err(e)) => {
                warn!("historian: chiusura righe interrotte fallita: {e}");
                0
            }
            Err(e) => {
                warn!("historian: chiusura righe interrotte, task panicked: {e}");
                0
            }
        }
    }

    /// The rows a previous run left open (no return to normal, or no
    /// acknowledgement) and not interrupted: the last one for each alarm,
    /// oldest alarm first (30-11-2026, plan
    /// `docs/plans/2026-11-30-allarmi-che-sopravvivono-al-riavvio.md`). The
    /// alarm engine resumes them at start-up, before
    /// [`Self::chiudi_eventi_interrotti`] closes the others.
    pub async fn open_alarm_events(&self) -> Vec<AlarmEvent> {
        let mut out: Vec<AlarmEvent> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        // Newest first, so the first row of each alarm is its last one.
        for ev in self.query_alarm_events(None, None, None, 100_000).await {
            // A suppressed or shelved row is closed: it needs no
            // acknowledgement.
            if ev.interrotto
                || ev.suppressed
                || ev.shelved
                || (ev.ts_normalized_ms.is_some() && ev.ts_acked_ms.is_some())
            {
                continue;
            }
            if seen.insert(ev.alarm_id.clone()) {
                out.push(ev);
            }
        }
        out.reverse();
        out
    }

    /// Query alarm events with optional filters. Returns events newest-first, up to `limit`.
    pub async fn query_alarm_events(
        &self,
        alarm_id: Option<&str>,
        from_ms: Option<u64>,
        to_ms: Option<u64>,
        limit: usize,
    ) -> Vec<AlarmEvent> {
        let conn = self.conn.clone();
        let alarm_id = alarm_id.map(str::to_string);
        let res = task::spawn_blocking(move || -> rusqlite::Result<Vec<AlarmEvent>> {
            let c = conn.blocking_lock();
            // Use NULL-guard pattern: (?2 IS NULL OR col = ?2) avoids dynamic SQL.
            let mut stmt = c.prepare(
                "SELECT alarm_id, alarm_message, severity, ts_activated_ms, \
                        ts_acked_ms, ts_normalized_ms, duration_s, acked_by, interrotto, suppressed, shelved \
                   FROM alarm_events \
                  WHERE (?2 IS NULL OR alarm_id = ?2) \
                    AND (?3 IS NULL OR ts_activated_ms >= ?3) \
                    AND (?4 IS NULL OR ts_activated_ms <= ?4) \
                  ORDER BY ts_activated_ms DESC \
                  LIMIT ?1",
            )?;
            let rows = stmt.query_map(
                params![
                    limit as i64,
                    alarm_id,
                    from_ms.map(|v| v as i64),
                    to_ms.map(|v| v as i64),
                ],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, Option<i64>>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                        r.get::<_, Option<f64>>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, bool>(8)?,
                        r.get::<_, bool>(9)?,
                        r.get::<_, bool>(10)?,
                    ))
                },
            )?;
            let mut events = Vec::new();
            for r in rows {
                let (
                    aid,
                    msg,
                    sev_str,
                    ts_act,
                    ts_ack,
                    ts_norm,
                    dur,
                    acked_by,
                    interrotto,
                    suppressed,
                    shelved,
                ) = r?;
                let severity = match sev_str.as_str() {
                    "Info" => AlarmSeverity::Info,
                    "Critical" => AlarmSeverity::Critical,
                    _ => AlarmSeverity::Warning,
                };
                events.push(AlarmEvent {
                    alarm_id: aid,
                    alarm_message: msg,
                    severity,
                    ts_activated_ms: ts_act as u64,
                    ts_acked_ms: ts_ack.map(|v| v as u64),
                    ts_normalized_ms: ts_norm.map(|v| v as u64),
                    duration_s: dur,
                    acked_by,
                    interrotto,
                    suppressed,
                    shelved,
                });
            }
            Ok(events)
        })
        .await;
        match res {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                warn!("historian: query_alarm_events db error: {e}");
                vec![]
            }
            Err(e) => {
                warn!("historian: query_alarm_events task panicked: {e}");
                vec![]
            }
        }
    }

    /// Tag che hanno campioni nel database.
    ///
    /// Non coincide con i tag del progetto: un tag rinominato o rimosso lascia il
    /// proprio storico nel DB, e quello storico non è raggiungibile da nessuna
    /// pagina — è la definizione di "orfano" nella gestione database.
    pub async fn distinct_tags(&self) -> anyhow::Result<Vec<String>> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<Vec<String>> {
            let c = conn.blocking_lock();
            let mut stmt = c.prepare(SQL_TAG_DISTINTI)?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await?
    }

    /// Pulisce lo storico gonfiato dalla doppia scrittura di prima del
    /// 26-09-2026 (vedi `Historian::record`): toglie i campioni dei tag che non
    /// stanno in `tenere` (quelli senza `history: true`, compreso l'eventuale
    /// tag col nome vuoto) e, per quelli che ci stanno, le **ripetizioni** —
    /// il campione con valore e qualità uguali al precedente dello stesso tag.
    /// L'ultimo campione di ogni tag resta sempre: dice «fino a qui valeva
    /// così». I grafici disegnano gli stessi gradini.
    ///
    /// Con `anteprima` conta e basta. Tutto in una transazione; lo spazio si
    /// recupera dopo, con `vacuum()`.
    pub async fn pulisci_storico(
        &self,
        tenere: Vec<String>,
        anteprima: bool,
    ) -> anyhow::Result<EsitoPulizia> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<EsitoPulizia> {
            let mut c = conn.blocking_lock();
            let tx = c.transaction()?;
            tx.execute_batch(
                "CREATE TEMP TABLE IF NOT EXISTS pul_tenere(tag TEXT PRIMARY KEY);
                 DELETE FROM pul_tenere;
                 DROP TABLE IF EXISTS pul_ripetuti;",
            )?;
            {
                let mut ins = tx.prepare("INSERT OR IGNORE INTO pul_tenere(tag) VALUES (?1)")?;
                for t in &tenere {
                    ins.execute(params![t])?;
                }
            }
            tx.execute_batch(
                "CREATE TEMP TABLE pul_ripetuti AS
                   SELECT tag_id, ts_ms FROM (
                     SELECT tag_id, ts_ms, tipo, valore, qualita,
                            LAG(tipo)    OVER w AS pt,
                            LAG(valore)  OVER w AS pv,
                            LAG(qualita) OVER w AS pq,
                            LEAD(ts_ms)  OVER w AS nx
                       FROM campioni
                      WHERE tag_id IN (SELECT id FROM tag_storico WHERE nome IN (SELECT tag FROM pul_tenere))
                     WINDOW w AS (PARTITION BY tag_id ORDER BY ts_ms))
                   WHERE tipo = pt AND valore IS pv AND qualita = pq AND nx IS NOT NULL;",
            )?;
            const FUORI: &str = "tag_id NOT IN (SELECT id FROM tag_storico WHERE nome IN (SELECT tag FROM pul_tenere))";
            let non_storicizzati: i64 =
                tx.query_row(&format!("SELECT COUNT(*) FROM campioni WHERE {FUORI}"), [], |r| r.get(0))?;
            let ripetuti: i64 = tx.query_row("SELECT COUNT(*) FROM pul_ripetuti", [], |r| r.get(0))?;
            let totale: i64 = tx.query_row("SELECT COUNT(*) FROM campioni", [], |r| r.get(0))?;
            if anteprima {
                tx.rollback()?;
            } else {
                tx.execute(&format!("DELETE FROM campioni WHERE {FUORI}"), [])?;
                tx.execute(
                    "DELETE FROM campioni WHERE (tag_id, ts_ms) IN (SELECT tag_id, ts_ms FROM pul_ripetuti)",
                    [],
                )?;
                tx.execute_batch("DROP TABLE IF EXISTS pul_ripetuti; DELETE FROM pul_tenere;")?;
                tx.commit()?;
            }
            Ok(EsitoPulizia {
                non_storicizzati: non_storicizzati as u64,
                ripetuti: ripetuti as u64,
                restanti: (totale - non_storicizzati - ripetuti).max(0) as u64,
            })
        })
        .await?
    }

    /// Cancella tutti i campioni di un tag. Ritorna quante righe sono sparite.
    ///
    /// Lo spazio su disco **non** si libera da sé: SQLite riusa le pagine ma non
    /// restringe il file. Serve `vacuum()` dopo, ed è la ragione per cui i due
    /// comandi stanno accanto nella UI.
    pub async fn delete_tag(&self, tag: &str) -> anyhow::Result<u64> {
        let conn = self.conn.clone();
        let tag = tag.to_string();
        task::spawn_blocking(move || -> anyhow::Result<u64> {
            let c = conn.blocking_lock();
            let n = c.execute(
                "DELETE FROM campioni WHERE tag_id = (SELECT id FROM tag_storico WHERE nome = ?1)",
                params![tag],
            )?;
            c.execute("DELETE FROM tag_storico WHERE nome = ?1", params![tag])?;
            Ok(n as u64)
        })
        .await?
    }

    /// Applies the tag renames of the project, in order, one time each (plan
    /// `2026-11-27-cambio-di-nome-del-progetto`, part C). The table
    /// `tag_renames_applied` keeps the ids that this database applied.
    ///
    /// For each entry that is not applied:
    /// - `from` is not in the history: the entry is only marked;
    /// - `to` is not in the history: the row of `from` gets the new name;
    /// - both are in the history: the samples of `from` move to `to`. On the
    ///   same timestamp the sample of `to` stays.
    ///
    /// While the migration from the old format runs (`samples_vecchi` exists),
    /// nothing changes and nothing is marked: the migration finds the tags by
    /// name. The next open tries again.
    ///
    /// The queue is written first, so that no sample of `from` arrives after
    /// the rename. All the entries go in one transaction.
    pub async fn apply_tag_renames(
        &self,
        renames: &[hmi_core::project::TagRename],
    ) -> anyhow::Result<TagRenameOutcome> {
        if renames.is_empty() {
            return Ok(TagRenameOutcome::default());
        }
        self.svuota().await;
        let conn = self.conn.clone();
        let renames = renames.to_vec();
        task::spawn_blocking(move || -> anyhow::Result<TagRenameOutcome> {
            let mut c = conn.blocking_lock();
            apply_tag_renames_on(&mut c, &renames)
        })
        .await?
    }

    /// `VACUUM` + checkpoint del WAL. Ritorna la dimensione del file prima e dopo.
    ///
    /// Il checkpoint serve perché qui SQLite gira in WAL: senza `TRUNCATE` il
    /// `-wal` resta grande e il recupero di spazio sembra non aver funzionato.
    pub async fn vacuum(&self) -> anyhow::Result<(u64, u64)> {
        let file_size = |p: &std::path::Path| -> u64 {
            let main = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            let wal = std::fs::metadata(p.with_extension("db-wal"))
                .map(|m| m.len())
                .unwrap_or(0);
            main + wal
        };
        // Il checkpoint va fatto PRIMA di misurare, non insieme al VACUUM.
        // Misurando `main + wal` a WAL ancora pieno, il confronto registrava lo
        // spostamento dei dati dal WAL al file principale invece dello spazio
        // liberato — e riportava il file *cresciuto* dopo un VACUUM riuscito.
        // Visto in `scripts/check_database_mgmt.sh`: 1.161.848 → 1.276.888 byte.
        let conn = self.conn.clone();
        {
            let conn = conn.clone();
            task::spawn_blocking(move || -> anyhow::Result<()> {
                let c = conn.blocking_lock();
                c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
                Ok(())
            })
            .await??;
        }
        let before = file_size(&self.path);
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.blocking_lock();
            // Anche DOPO serve il checkpoint: in modalità WAL il VACUUM riscrive
            // l'intero database nel nuovo WAL, quindi misurando subito si
            // conterebbe due volte lo stesso contenuto — il file risultava
            // cresciuto di mezzo megabyte dopo aver liberato spazio.
            c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
            Ok(())
        })
        .await??;
        Ok((before, file_size(&self.path)))
    }

    /// Write a consistent, compacted copy of the live database to `dest`,
    /// via SQLite's own `VACUUM INTO` — unlike a raw file copy (`std::fs::copy`
    /// on `self.path()`), this is safe to run while the connection keeps
    /// recording live samples: SQLite guarantees the destination is a
    /// point-in-time snapshot, not a torn read of a WAL-mode file.
    pub async fn vacuum_into(&self, dest: &std::path::Path) -> anyhow::Result<()> {
        let conn = self.conn.clone();
        let dest = dest.to_path_buf();
        task::spawn_blocking(move || -> anyhow::Result<()> {
            let c = conn.blocking_lock();
            let dest_str = dest.to_string_lossy().into_owned();
            c.execute("VACUUM INTO ?1", params![dest_str])?;
            Ok(())
        })
        .await??;
        Ok(())
    }

    /// Replace the database file at `path` with `bytes`, keeping the previous
    /// file as a timestamped backup (`<path>.bak-<epoch_ms>`) instead of
    /// deleting it outright. Deliberately does **not** touch any already-open
    /// `SqliteStore` connection to the old file — a POSIX rename doesn't
    /// affect existing file descriptors, so a live process keeps writing to
    /// the old (now-renamed-away) inode until it restarts and reopens
    /// `path`. Callers must surface that a restart is required; this
    /// function only performs the on-disk swap. Also drops the old file's
    /// stale `-wal`/`-shm` sidecars, which don't apply to the new database.
    pub async fn replace_file_at(
        path: &std::path::Path,
        bytes: Vec<u8>,
    ) -> anyhow::Result<std::path::PathBuf> {
        let path = path.to_path_buf();
        task::spawn_blocking(move || -> anyhow::Result<std::path::PathBuf> {
            let backup = std::path::PathBuf::from(format!(
                "{}.bak-{}",
                path.display(),
                crate::backend::now_ms(),
            ));
            if path.exists() {
                std::fs::rename(&path, &backup)?;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, &bytes)?;
            let _ = std::fs::remove_file(path.with_extension("db-wal"));
            let _ = std::fs::remove_file(path.with_extension("db-shm"));
            Ok(backup)
        })
        .await?
    }

    /// Delete excess rows per tag, keeping only the `max_rows` most-recent.
    /// Returns total rows deleted.
    pub async fn prune_excess_rows(&self, max_rows: u64) -> anyhow::Result<u64> {
        let conn = self.conn.clone();
        task::spawn_blocking(move || -> anyhow::Result<u64> {
            let c = conn.blocking_lock();
            let mut tags: Vec<i64> = Vec::new();
            {
                let mut stmt = c.prepare("SELECT id FROM tag_storico")?;
                let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
                for r in rows { tags.push(r?); }
            }
            let mut deleted = 0u64;
            for tag in &tags {
                let count: i64 = c.query_row(
                    "SELECT COUNT(*) FROM campioni WHERE tag_id = ?1",
                    params![tag], |r| r.get(0),
                ).optional()?.unwrap_or(0);
                if count as u64 > max_rows {
                    let cutoff: i64 = c.query_row(
                        "SELECT ts_ms FROM campioni WHERE tag_id = ?1 ORDER BY ts_ms DESC LIMIT 1 OFFSET ?2",
                        params![tag, max_rows as i64],
                        |r| r.get(0),
                    )?;
                    let n = c.execute(
                        "DELETE FROM campioni WHERE tag_id = ?1 AND ts_ms <= ?2",
                        params![tag, cutoff],
                    )?;
                    deleted += n as u64;
                }
            }
            Ok(deleted)
        }).await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riga(id: &str, ts: u64) -> AlarmEvent {
        AlarmEvent {
            alarm_id: id.into(),
            alarm_message: "sopra 80".into(),
            severity: AlarmSeverity::Critical,
            ts_activated_ms: ts,
            ts_acked_ms: None,
            ts_normalized_ms: None,
            duration_s: None,
            acked_by: None,
            interrotto: false,
            suppressed: false,
            shelved: false,
        }
    }

    /// La riga di uno scatto si scrive allo scatto e si **aggiorna**, non si
    /// duplica: è ciò che rende possibile lo storico dallo scatto (25-09-2026).
    #[tokio::test]
    async fn upsert_scrive_e_poi_aggiorna_la_stessa_riga() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("a.db")).await.unwrap();
        let mut ev = riga("a1", 1000);
        store.upsert_alarm_event(&ev).await;
        ev.ts_normalized_ms = Some(5000);
        ev.duration_s = Some(4.0);
        store.upsert_alarm_event(&ev).await;
        store.upsert_alarm_event(&riga("a1", 9000)).await;
        let righe = store.query_alarm_events(Some("a1"), None, None, 10).await;
        assert_eq!(righe.len(), 2, "due scatti, due righe");
        assert_eq!(righe[1], ev, "la prima riga è aggiornata, non duplicata");
    }

    /// Un database scritto prima della colonna `interrotto` si apre, e la
    /// riceve: senza migrazione ogni scrittura fallirebbe.
    #[tokio::test]
    async fn un_database_vecchio_riceve_la_colonna_interrotto() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vecchio.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE alarm_events (id INTEGER PRIMARY KEY AUTOINCREMENT, alarm_id TEXT NOT NULL, \
                 alarm_message TEXT NOT NULL DEFAULT '', severity TEXT NOT NULL DEFAULT 'Warning', \
                 ts_activated_ms INTEGER NOT NULL, ts_acked_ms INTEGER, ts_normalized_ms INTEGER, \
                 duration_s REAL, acked_by TEXT); \
                 INSERT INTO alarm_events (alarm_id, ts_activated_ms, ts_acked_ms, ts_normalized_ms) VALUES ('v', 1, 2, 3);",
            )
            .unwrap();
        }
        let store = SqliteStore::open(&path).await.unwrap();
        let righe = store.query_alarm_events(None, None, None, 10).await;
        assert_eq!(righe.len(), 1);
        assert!(!righe[0].interrotto);
        store.upsert_alarm_event(&riga("a1", 1000)).await;
        assert_eq!(
            store.query_alarm_events(None, None, None, 10).await.len(),
            2
        );
    }

    /// The open rows of a previous run, the last one for each alarm: not the
    /// complete ones, not the interrupted ones (30-11-2026).
    #[tokio::test]
    async fn the_open_rows_are_the_last_open_one_of_each_alarm() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("a.db")).await.unwrap();
        let mut old = riga("pump", 1000);
        old.interrotto = true;
        old.ts_normalized_ms = Some(1500);
        store.upsert_alarm_event(&old).await;
        store.upsert_alarm_event(&riga("pump", 2000)).await;
        let mut not_acked = riga("shutter", 3000);
        not_acked.ts_normalized_ms = Some(3500);
        store.upsert_alarm_event(&not_acked).await;
        let mut complete = riga("done", 4000);
        complete.ts_acked_ms = Some(4100);
        complete.ts_normalized_ms = Some(4200);
        store.upsert_alarm_event(&complete).await;

        let open = store.open_alarm_events().await;
        let keys: Vec<(&str, u64)> = open
            .iter()
            .map(|e| (e.alarm_id.as_str(), e.ts_activated_ms))
            .collect();
        assert_eq!(keys, vec![("pump", 2000), ("shutter", 3000)]);
    }

    /// The whole restart with the real store (30-11-2026): first run, the
    /// alarm fires and its row is written; the runtime stops; the next run
    /// resumes the row, closes nothing, and the same value sends nothing.
    #[tokio::test]
    async fn a_restart_keeps_the_row_and_sends_nothing() {
        use hmi_core::{AlarmDb, AlarmDef, TagState};
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(SqliteStore::open(dir.path().join("a.db")).await.unwrap());
        let def: AlarmDef = serde_yaml::from_str(
            "id: pump\ntag: pump.power\nlevels:\n- condition: {kind: below, threshold: 0.1}\n  severity: Critical\n  message: pump OFF\n",
        )
        .unwrap();
        let zero = TagState {
            value: TagValue::Float(0.0),
            quality: TagQuality::Good,
            timestamp_ms: 1,
        };
        let project = Some(dir.path().to_path_buf());

        // First run.
        let first = AlarmDb::new(16);
        first.carica(vec![def.clone()], project.clone()).await;
        let s1 = store.clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<AlarmEvent>();
        first
            .set_journal_callback(move |ev| {
                let _ = tx.send(ev);
            })
            .await;
        first.evaluate("pump.power", &zero).await;
        let row = rx.recv().await.unwrap();
        s1.upsert_alarm_event(&row).await;

        // Second run: a new process, the same store.
        let second = AlarmDb::new(16);
        second.carica(vec![def], project).await;
        let resumed = second
            .resume_from_journal(store.open_alarm_events().await)
            .await;
        assert_eq!(resumed, vec![("pump".to_string(), row.ts_activated_ms)]);
        let alive = second.eventi_aperti().await;
        assert_eq!(
            store
                .chiudi_eventi_interrotti(hmi_core::now_ms(), &alive)
                .await,
            0
        );
        let mut notify = second.subscribe();
        second.evaluate("pump.power", &zero).await;
        assert!(
            notify.try_recv().is_err(),
            "no new activation, no notification"
        );
        let rows = store.query_alarm_events(Some("pump"), None, None, 10).await;
        assert_eq!(rows.len(), 1, "one row, not interrupted: {rows:?}");
        assert!(!rows[0].interrotto);
    }

    /// Le righe aperte da un giro precedente (una caduta) si chiudono come
    /// interrotte; quelle complete non si toccano.
    #[tokio::test]
    async fn le_righe_aperte_si_chiudono_come_interrotte() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("a.db")).await.unwrap();
        store.upsert_alarm_event(&riga("aperta", 1000)).await;
        let mut completa = riga("completa", 2000);
        completa.ts_acked_ms = Some(2500);
        completa.ts_normalized_ms = Some(3000);
        completa.duration_s = Some(1.0);
        store.upsert_alarm_event(&completa).await;

        // Uno scatto ripreso dagli allarmi (ricarica dello stesso progetto)
        // resta aperto: l'allarme è ancora in corso.
        store.upsert_alarm_event(&riga("ripresa", 1500)).await;
        let vive = vec![("ripresa".to_string(), 1500)];
        assert_eq!(store.chiudi_eventi_interrotti(11_000, &vive).await, 1);
        let ripresa = &store
            .query_alarm_events(Some("ripresa"), None, None, 1)
            .await[0];
        assert!(!ripresa.interrotto);
        assert_eq!(ripresa.ts_normalized_ms, None);
        let aperta = &store
            .query_alarm_events(Some("aperta"), None, None, 1)
            .await[0];
        assert!(aperta.interrotto);
        assert_eq!(aperta.ts_normalized_ms, Some(11_000));
        assert_eq!(aperta.duration_s, Some(10.0));
        let completa_letta = &store
            .query_alarm_events(Some("completa"), None, None, 1)
            .await[0];
        assert_eq!(completa_letta, &completa);
    }

    /// A row closed by a suppression by design (17-12-2026) has no ack and
    /// needs none: a restart does not resume it, and does not mark it as
    /// interrupted. The flag survives the write and the read.
    #[tokio::test]
    async fn a_suppressed_row_is_closed_and_stays_so() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("a.db")).await.unwrap();
        let mut suppressed = riga("night", 1000);
        suppressed.ts_normalized_ms = Some(2000);
        suppressed.duration_s = Some(1.0);
        suppressed.suppressed = true;
        store.upsert_alarm_event(&suppressed).await;

        assert!(store.open_alarm_events().await.is_empty(), "not resumed");
        assert_eq!(store.chiudi_eventi_interrotti(9_000, &[]).await, 0);
        let read = &store.query_alarm_events(Some("night"), None, None, 1).await[0];
        assert_eq!(read, &suppressed);
    }

    /// A database written before the `suppressed` column opens and gets it.
    #[tokio::test]
    async fn an_old_database_gets_the_suppressed_column() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE alarm_events (id INTEGER PRIMARY KEY AUTOINCREMENT, alarm_id TEXT NOT NULL, \
                 alarm_message TEXT NOT NULL DEFAULT '', severity TEXT NOT NULL DEFAULT 'Warning', \
                 ts_activated_ms INTEGER NOT NULL, ts_acked_ms INTEGER, ts_normalized_ms INTEGER, \
                 duration_s REAL, acked_by TEXT, interrotto INTEGER NOT NULL DEFAULT 0); \
                 INSERT INTO alarm_events (alarm_id, ts_activated_ms) VALUES ('v', 1);",
            )
            .unwrap();
        }
        let store = SqliteStore::open(&path).await.unwrap();
        let rows = store.query_alarm_events(None, None, None, 10).await;
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].suppressed);
        assert!(!rows[0].shelved, "and the shelved column (18-12-2026)");
    }

    /// A row closed by a shelve (ISA-18.2, 18-12-2026) needs no ack: a
    /// restart does not resume it, and does not mark it as interrupted. The
    /// flag survives the write and the read.
    #[tokio::test]
    async fn a_shelved_row_is_closed_and_stays_so() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("a.db")).await.unwrap();
        let mut shelved = riga("pump", 1000);
        shelved.ts_normalized_ms = Some(2000);
        shelved.duration_s = Some(1.0);
        shelved.shelved = true;
        store.upsert_alarm_event(&shelved).await;

        assert!(store.open_alarm_events().await.is_empty(), "not resumed");
        assert_eq!(store.chiudi_eventi_interrotti(9_000, &[]).await, 0);
        let read = &store.query_alarm_events(Some("pump"), None, None, 1).await[0];
        assert_eq!(read, &shelved);
    }
    /// Dal 27-10-2026 `append` **accoda**: il disco lo tocca `svuota`, una
    /// transazione per lotto invece di una per campione. A 153 campioni al
    /// secondo — la misura del WP630 — erano 153 transazioni al secondo.
    #[tokio::test]
    async fn append_accoda_e_svuota_scrive_il_lotto() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("h.db")).await.unwrap();
        for ts in 1..=3u64 {
            store
                .append(
                    "t",
                    &Sample {
                        ts_ms: ts,
                        value: TagValue::Float(ts as f64),
                        quality: TagQuality::Good,
                    },
                )
                .await;
        }
        assert_eq!(store.in_coda(), 3, "aspettano in coda");
        assert_eq!(
            store.total_samples().await.unwrap(),
            0,
            "sul disco non c'è ancora niente"
        );

        assert_eq!(store.svuota().await, 3, "il lotto scritto");
        assert_eq!(store.in_coda(), 0, "la coda è vuota");
        assert_eq!(
            store.total_samples().await.unwrap(),
            3,
            "e ora sono sul disco"
        );
        assert_eq!(store.query_range("t", 0, 10).await.len(), 3);

        // Svuotare a vuoto non costa una transazione: è il caso normale fra
        // un campione e l'altro su un impianto fermo.
        assert_eq!(store.svuota().await, 0);
    }

    /// Lo stesso tag torna decine di volte in un lotto: il suo id si cerca una
    /// volta sola, e i campioni finiscono comunque tutti al loro posto.
    #[tokio::test]
    async fn un_lotto_con_piu_tag_li_tiene_separati() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("h.db")).await.unwrap();
        for ts in 1..=10u64 {
            store
                .append(
                    "a",
                    &Sample {
                        ts_ms: ts,
                        value: TagValue::Int(ts as i64),
                        quality: TagQuality::Good,
                    },
                )
                .await;
            store
                .append(
                    "b",
                    &Sample {
                        ts_ms: ts,
                        value: TagValue::Float(0.5),
                        quality: TagQuality::Bad,
                    },
                )
                .await;
        }
        assert_eq!(store.svuota().await, 20);
        assert_eq!(store.query_range("a", 0, 100).await.len(), 10);
        assert_eq!(store.query_range("b", 0, 100).await.len(), 10);
        assert_eq!(store.distinct_tags().await.unwrap(), ["a", "b"]);
    }

    #[tokio::test]
    async fn vacuum_into_produces_a_consistent_copy() {
        let dir = std::env::temp_dir().join(format!(
            "sws-historian-vacuum-into-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src_path = dir.join("src.db");
        let dest_path = dir.join("dest.db");

        let store = SqliteStore::open(&src_path).await.unwrap();
        for i in 0..5u64 {
            let sample = Sample {
                ts_ms: i * 10,
                value: TagValue::Float(i as f64),
                quality: TagQuality::Good,
            };
            store.append("t", &sample).await;
        }
        store.svuota().await;

        store.vacuum_into(&dest_path).await.unwrap();

        let dest_store = SqliteStore::open(&dest_path).await.unwrap();
        let dest_samples = dest_store.query_range("t", 0, 1_000_000).await;
        assert_eq!(dest_samples.len(), 5);
        assert_eq!(dest_samples[0].ts_ms, 0);
        assert_eq!(dest_samples.last().unwrap().ts_ms, 40);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// La ricerca a salti dà gli stessi tag di `SELECT DISTINCT`, in ordine,
    /// e il ricaricamento all'apertura li trova tutti con i loro ultimi campioni.
    #[test]
    fn ogni_valore_torna_com_era() {
        use std::collections::BTreeMap;
        let mut st = BTreeMap::new();
        st.insert("a".to_string(), TagValue::Int(1));
        st.insert("b".to_string(), TagValue::Str("x".into()));
        for v in [
            TagValue::Bool(true),
            TagValue::Bool(false),
            TagValue::Int(9_007_199_254_740_993), // oltre 2^53: un REAL lo perderebbe
            TagValue::Int(-5),
            TagValue::Float(3.0), // intero ma Float: deve restare Float
            TagValue::Float(52.08393020255071),
            TagValue::Str("ciao «mondo»".into()),
            TagValue::Array(vec![TagValue::Int(1), TagValue::Float(2.5)]),
            TagValue::Struct(st),
        ] {
            let (t, x) = codifica(&v);
            assert_eq!(decodifica(t, x), v);
        }
        for q in [TagQuality::Good, TagQuality::Uncertain, TagQuality::Bad] {
            assert_eq!(qualita_da(qualita_num(&q)), q);
        }
    }

    /// Un database del formato di prima (nome in ogni riga, valore JSON,
    /// qualità in parole) si apre già convertito: stesse letture, stessa vista
    /// `samples` per chi lo legge a mano, e più piccolo.
    #[tokio::test]
    async fn il_formato_vecchio_si_converte_all_apertura() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("historian.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE samples (tag TEXT NOT NULL, ts_ms INTEGER NOT NULL, value TEXT NOT NULL,
                     quality TEXT NOT NULL, PRIMARY KEY (tag, ts_ms)) WITHOUT ROWID;
                 CREATE INDEX idx_samples_ts ON samples(ts_ms);",
            )
            .unwrap();
            let righe = [
                ("finestra.cucina", 10, "true", "Good"),
                ("finestra.cucina", 20, "false", "Bad"),
                ("contatore", 10, "9007199254740993", "Good"),
                ("temperatura", 10, "21.5", "Uncertain"),
                ("temperatura", 20, "22.0", "Good"),
                ("stato.nome", 10, "\"Soggiorno\"", "Good"),
                ("array", 10, "[1,2.5]", "Good"),
                ("rotto", 10, "non è json", "Good"),
            ];
            for (t, ts, v, q) in righe {
                c.execute(
                    "INSERT INTO samples VALUES (?1, ?2, ?3, ?4)",
                    params![t, ts, v, q],
                )
                .unwrap();
            }
            for i in 0..2000 {
                c.execute(
                    "INSERT INTO samples VALUES ('carico.lungo.nome.del.tag', ?1, ?2, 'Good')",
                    params![1000 + i, format!("{}.5", i)],
                )
                .unwrap();
            }
        }
        let store = SqliteStore::open(&path).await.unwrap();
        store.attendi_migrazione().await;
        assert_eq!(store.total_samples().await.unwrap(), 2008);
        let q = |t: &'static str| {
            let s = store.clone();
            async move { s.query_range(t, 0, 10_000).await }
        };
        assert_eq!(
            q("finestra.cucina")
                .await
                .iter()
                .map(|s| s.value.clone())
                .collect::<Vec<_>>(),
            vec![TagValue::Bool(true), TagValue::Bool(false)]
        );
        assert_eq!(q("finestra.cucina").await[1].quality, TagQuality::Bad);
        assert_eq!(
            q("contatore").await[0].value,
            TagValue::Int(9_007_199_254_740_993)
        );
        assert_eq!(q("temperatura").await[1].value, TagValue::Float(22.0));
        assert_eq!(q("temperatura").await[0].quality, TagQuality::Uncertain);
        assert_eq!(
            q("stato.nome").await[0].value,
            TagValue::Str("Soggiorno".into())
        );
        assert_eq!(
            q("array").await[0].value,
            TagValue::Array(vec![TagValue::Int(1), TagValue::Float(2.5)])
        );
        assert_eq!(
            q("rotto").await[0].value,
            TagValue::Str("non è json".into())
        );
        assert_eq!(store.distinct_tags().await.unwrap().len(), 7);
        // La vista per chi legge il file a mano.
        let c = Connection::open(&path).unwrap();
        let (v, qq): (String, String) = c
            .query_row(
                "SELECT value, quality FROM samples WHERE tag = 'temperatura' AND ts_ms = 10",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((v.as_str(), qq.as_str()), ("21.5", "Uncertain"));
        let tipo: String = c
            .query_row(
                "SELECT type FROM sqlite_master WHERE name = 'samples'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tipo, "view");
        // Una seconda apertura non rifà niente.
        drop(store);
        let store = SqliteStore::open(&path).await.unwrap();
        assert_eq!(store.total_samples().await.unwrap(), 2008);
    }

    /// Una migrazione interrotta (processo fermato a metà) riparte da dove era
    /// arrivata, e intanto le registrazioni dal vivo vanno nel formato nuovo.
    #[tokio::test]
    async fn la_migrazione_interrotta_riprende_e_il_vivo_non_aspetta() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("historian.db");
        {
            let mut c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE samples (tag TEXT NOT NULL, ts_ms INTEGER NOT NULL, value TEXT NOT NULL,
                     quality TEXT NOT NULL, PRIMARY KEY (tag, ts_ms)) WITHOUT ROWID;",
            )
            .unwrap();
            let tx = c.transaction().unwrap();
            for i in 0..12_000i64 {
                tx.execute(
                    "INSERT INTO samples VALUES ('a', ?1, ?2, 'Good')",
                    params![i, format!("{i}.25")],
                )
                .unwrap();
            }
            tx.commit().unwrap();
            // Il primo pezzo, come se un processo si fosse fermato dopo un lotto.
            assert!(prepara_migrazione(&mut c).unwrap());
            let id = id_tag(&c, "a").unwrap();
            for i in 0..5_000i64 {
                c.execute(
                    "INSERT INTO campioni VALUES (?1, ?2, 2, ?3, 0)",
                    params![id, i, i as f64 + 0.25],
                )
                .unwrap();
            }
            c.execute("DELETE FROM samples_vecchi WHERE ts_ms < 5000", [])
                .unwrap();
        }
        let store = SqliteStore::open(&path).await.unwrap();
        // Il vivo scrive anche a migrazione in corso. Dal 27-10-2026 `append`
        // accoda e `svuota` scrive: qui si chiede la scrittura subito, perché
        // è proprio quella che deve convivere con la migrazione.
        store
            .append(
                "b",
                &Sample {
                    ts_ms: 99_999,
                    value: TagValue::Int(7),
                    quality: TagQuality::Good,
                },
            )
            .await;
        store.svuota().await;
        store.attendi_migrazione().await;
        assert_eq!(store.total_samples().await.unwrap(), 12_001);
        let a = store.query_range("a", 0, 20_000).await;
        assert_eq!(a.len(), 12_000);
        assert_eq!(a[11_999].value, TagValue::Float(11_999.25));
        assert_eq!(
            store.query_range("b", 0, 200_000).await[0].value,
            TagValue::Int(7)
        );
        let c = Connection::open(&path).unwrap();
        let resta: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'samples_vecchi'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            resta, 0,
            "a migrazione finita la tabella vecchia non c'è più"
        );
    }

    /// La registrazione dal vivo che scrive di continuo durante la migrazione
    /// non deve fermarla: al TC620, con la transazione differita, il primo
    /// lotto falliva con «database is locked» dopo 50 ms (03-10-2026).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn la_migrazione_regge_le_scritture_dal_vivo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("historian.db");
        {
            let mut c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE samples (tag TEXT NOT NULL, ts_ms INTEGER NOT NULL, value TEXT NOT NULL,
                     quality TEXT NOT NULL, PRIMARY KEY (tag, ts_ms)) WITHOUT ROWID;",
            )
            .unwrap();
            let tx = c.transaction().unwrap();
            for i in 0..40_000i64 {
                tx.execute(
                    "INSERT INTO samples VALUES (?1, ?2, ?3, 'Good')",
                    params![format!("t{}", i % 20), i, format!("{i}.5")],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        let store = SqliteStore::open(&path).await.unwrap();
        let mut scritti = 0u64;
        let mut ts = 1_000_000u64;
        while store.migrazione_in_corso() {
            store
                .append(
                    "vivo",
                    &Sample {
                        ts_ms: ts,
                        value: TagValue::Float(1.0),
                        quality: TagQuality::Good,
                    },
                )
                .await;
            // Scrittura subito, non fra dieci secondi: il punto della prova è
            // che il vivo e la migrazione si contendano lo stesso file.
            store.svuota().await;
            ts += 1;
            scritti += 1;
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        assert!(
            scritti > 0,
            "la migrazione è durata zero: il test non prova niente"
        );
        let c = Connection::open(&path).unwrap();
        let resta: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'samples_vecchi'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(resta, 0, "la migrazione si è fermata a metà");
        assert_eq!(
            store.total_samples().await.unwrap() as u64,
            40_000 + scritti
        );
    }

    /// La migrazione su un database vero, su una **copia**: conteggi per tag
    /// uguali, letture uguali, dimensione prima e dopo. Non gira da sola:
    /// `HMI_STORICO_PROVA=<historian.db> cargo test -p hmi-historian -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn migrazione_su_un_database_vero() {
        let Ok(orig) = std::env::var("HMI_STORICO_PROVA") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("historian.db");
        copia_coerente(std::path::Path::new(&orig), &path).unwrap();
        let prima_byte = std::fs::metadata(&path).unwrap().len();
        #[allow(clippy::type_complexity)]
        let (conti, campione): (Vec<(String, i64)>, Vec<(String, i64, String, String)>) = {
            let c = Connection::open(&path).unwrap();
            let conti = c
                .prepare("SELECT tag, COUNT(*) FROM samples GROUP BY tag ORDER BY tag")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            let campione = c
                .prepare(
                    "SELECT tag, ts_ms, value, quality FROM samples ORDER BY ts_ms DESC LIMIT 200",
                )
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            (conti, campione)
        };
        let t0 = std::time::Instant::now();
        let store = SqliteStore::open(&path).await.unwrap();
        let apertura = t0.elapsed();
        store.attendi_migrazione().await;
        let tempo = t0.elapsed();
        let dopo_byte = std::fs::metadata(&path).unwrap().len();
        let c = Connection::open(&path).unwrap();
        let conti_dopo: Vec<(String, i64)> = c
            .prepare("SELECT tag, COUNT(*) FROM samples GROUP BY tag ORDER BY tag")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(conti, conti_dopo, "stessi campioni per tag");
        for (tag, ts, v, q) in &campione {
            let s = store.query_range(tag, *ts as u64, *ts as u64).await;
            assert_eq!(s.len(), 1, "{tag} {ts}");
            let atteso: TagValue = serde_json::from_str(v).unwrap();
            assert_eq!(s[0].value, atteso, "{tag} {ts}");
            assert_eq!(format!("{:?}", s[0].quality), *q);
        }
        let righe: i64 = conti.iter().map(|(_, n)| n).sum();
        println!(
            "migrazione: {} tag, {righe} righe, {:.1} MB → {:.1} MB ({:.0} %), apertura {:.2} s, in sottofondo {:.1} s",
            conti.len(), prima_byte as f64 / 1e6, dopo_byte as f64 / 1e6,
            100.0 * dopo_byte as f64 / prima_byte as f64, apertura.as_secs_f64(), tempo.as_secs_f64()
        );
    }

    #[tokio::test]
    async fn tag_distinti_a_salti_come_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("s.db")).await.unwrap();
        for (tag, n) in [
            ("b.tag", 3u64),
            ("a.tag", 5),
            ("c.tag", 1),
            ("a.tag.figlio", 2),
        ] {
            for i in 0..n {
                let s = Sample {
                    ts_ms: 1_000 + i,
                    value: TagValue::Float(i as f64),
                    quality: TagQuality::Good,
                };
                store.append(tag, &s).await;
            }
        }
        store.svuota().await;
        let a_salti = store.distinct_tags().await.unwrap();
        assert_eq!(a_salti, ["a.tag", "a.tag.figlio", "b.tag", "c.tag"]);
        {
            let c = store.conn.lock().await;
            let mut st = c
                .prepare("SELECT DISTINCT tag FROM samples ORDER BY tag")
                .unwrap();
            let vecchio: Vec<String> = st
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            assert_eq!(a_salti, vecchio);
        }
        let ricaricati = store.restore_recent(2).await.unwrap();
        assert_eq!(ricaricati.len(), 4);
        assert!(ricaricati.iter().all(|(_, v)| v.len() <= 2));
        assert_eq!(store.full_stats().await.unwrap().4, 4, "tag_count");
        // Uno storico vuoto non dà tag, e non va in errore.
        let vuoto = SqliteStore::open(dir.path().join("v.db")).await.unwrap();
        assert!(vuoto.distinct_tags().await.unwrap().is_empty());
    }

    /// La pulizia toglie i tag non storicizzati e le ripetizioni, tiene i
    /// cambi (anche di sola qualità) e l'ultimo campione; l'anteprima conta e
    /// non tocca niente.
    #[tokio::test]
    async fn pulisci_storico_toglie_il_superfluo() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("p.db")).await.unwrap();
        let campione = |ts: u64, v: f64, q: TagQuality| Sample {
            ts_ms: ts,
            value: TagValue::Float(v),
            quality: q,
        };
        // storicizzato: 1 1 1 2 2 (Bad) 2 2 → restano 1(ts1) 2(ts4) 2Bad(ts5) 2(ts6) 2(ts7 ultimo)
        let serie = [
            (1, 1.0, TagQuality::Good),
            (2, 1.0, TagQuality::Good),
            (3, 1.0, TagQuality::Good),
            (4, 2.0, TagQuality::Good),
            (5, 2.0, TagQuality::Bad),
            (6, 2.0, TagQuality::Good),
            (7, 2.0, TagQuality::Good),
        ];
        for (ts, v, q) in serie {
            store.append("tenuto", &campione(ts, v, q)).await;
        }
        for ts in 1..=5 {
            store
                .append("scartato", &campione(ts, 0.0, TagQuality::Good))
                .await;
        }
        store.append("", &campione(1, 0.0, TagQuality::Bad)).await;
        store.svuota().await;

        let prova = store
            .pulisci_storico(vec!["tenuto".into()], true)
            .await
            .unwrap();
        assert_eq!(
            prova,
            EsitoPulizia {
                non_storicizzati: 6,
                ripetuti: 2,
                restanti: 5
            }
        );
        assert_eq!(
            store.total_samples().await.unwrap(),
            13,
            "l'anteprima non cancella"
        );

        let fatto = store
            .pulisci_storico(vec!["tenuto".into()], false)
            .await
            .unwrap();
        assert_eq!(fatto, prova);
        assert_eq!(store.distinct_tags().await.unwrap(), ["tenuto"]);
        let ts: Vec<u64> = store
            .query_range("tenuto", 0, 100)
            .await
            .iter()
            .map(|s| s.ts_ms)
            .collect();
        assert_eq!(ts, [1, 4, 5, 6, 7]);
    }

    // ── Tag renames (plan 2026-11-27-cambio-di-nome-del-progetto, part C) ──

    fn rn(id: &str, from: &str, to: &str) -> hmi_core::project::TagRename {
        hmi_core::project::TagRename {
            id: id.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    fn sample(ts: u64, v: f64) -> Sample {
        Sample {
            ts_ms: ts,
            value: TagValue::Float(v),
            quality: TagQuality::Good,
        }
    }

    async fn write(store: &SqliteStore, tag: &str, pts: &[(u64, f64)]) {
        for (ts, v) in pts {
            store.append(tag, &sample(*ts, *v)).await;
        }
        store.svuota().await;
    }

    async fn values(store: &SqliteStore, tag: &str) -> Vec<(u64, f64)> {
        store
            .query_range(tag, 0, u64::MAX / 2)
            .await
            .into_iter()
            .map(|s| match s.value {
                TagValue::Float(f) => (s.ts_ms, f),
                other => panic!("unexpected value {other:?}"),
            })
            .collect()
    }

    /// The simple case: the row of `from` gets the new name, the samples stay.
    #[tokio::test]
    async fn tag_rename_changes_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("h.db")).await.unwrap();
        write(&store, "a", &[(1, 1.0), (2, 2.0)]).await;
        let o = store
            .apply_tag_renames(&[rn("r1", "a", "b")])
            .await
            .unwrap();
        assert_eq!(o.applied, 1);
        assert!(values(&store, "a").await.is_empty());
        assert_eq!(values(&store, "b").await, [(1, 1.0), (2, 2.0)]);
        assert_eq!(store.distinct_tags().await.unwrap(), ["b"]);
    }

    /// `to` has samples too: the two merge, and on the same timestamp the
    /// sample of `to` stays.
    #[tokio::test]
    async fn tag_rename_merges_into_an_existing_tag() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("h.db")).await.unwrap();
        write(&store, "a", &[(1, 1.0), (2, 2.0), (3, 3.0)]).await;
        write(&store, "b", &[(3, 30.0), (4, 40.0)]).await;
        store
            .apply_tag_renames(&[rn("r1", "a", "b")])
            .await
            .unwrap();
        assert_eq!(
            values(&store, "b").await,
            [(1, 1.0), (2, 2.0), (3, 30.0), (4, 40.0)]
        );
        assert_eq!(store.distinct_tags().await.unwrap(), ["b"]);
        assert_eq!(store.total_samples().await.unwrap(), 4);
    }

    /// An entry applies one time only, also after a new open. A new tag `a`
    /// that records after the rename a→b keeps its samples.
    #[tokio::test]
    async fn tag_rename_applies_once_and_a_new_tag_with_the_old_name_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.db");
        let renames = [rn("r1", "a", "b")];
        {
            let store = SqliteStore::open(&path).await.unwrap();
            write(&store, "a", &[(1, 1.0)]).await;
            assert_eq!(store.apply_tag_renames(&renames).await.unwrap().applied, 1);
            // A new tag with the old name.
            write(&store, "a", &[(10, 10.0)]).await;
            assert_eq!(store.apply_tag_renames(&renames).await.unwrap().applied, 0);
        }
        let store = SqliteStore::open(&path).await.unwrap();
        assert_eq!(store.apply_tag_renames(&renames).await.unwrap().applied, 0);
        assert_eq!(values(&store, "a").await, [(10, 10.0)]);
        assert_eq!(values(&store, "b").await, [(1, 1.0)]);
    }

    /// a→b→c in order: the samples of `a` arrive at `c`. An entry whose
    /// `from` has no history is marked and does nothing.
    #[tokio::test]
    async fn tag_rename_chain_applies_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteStore::open(dir.path().join("h.db")).await.unwrap();
        write(&store, "a", &[(1, 1.0)]).await;
        let o = store
            .apply_tag_renames(&[rn("r1", "a", "b"), rn("r2", "b", "c"), rn("r3", "x", "y")])
            .await
            .unwrap();
        assert_eq!(o.applied, 3);
        assert_eq!(values(&store, "c").await, [(1, 1.0)]);
        assert_eq!(store.distinct_tags().await.unwrap(), ["c"]);
        // Already applied: a later list with the same ids changes nothing.
        write(&store, "b", &[(5, 5.0)]).await;
        let o = store
            .apply_tag_renames(&[rn("r1", "a", "b"), rn("r2", "b", "c")])
            .await
            .unwrap();
        assert_eq!(o.applied, 0);
        assert_eq!(values(&store, "b").await, [(5, 5.0)]);
    }

    /// While the migration from the old format is pending, nothing is applied
    /// and nothing is marked: the next open tries again.
    #[tokio::test]
    async fn tag_rename_waits_for_the_legacy_migration() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.db");
        let mut c = Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE samples (tag TEXT NOT NULL, ts_ms INTEGER NOT NULL, value TEXT NOT NULL,
                 quality TEXT NOT NULL, PRIMARY KEY (tag, ts_ms)) WITHOUT ROWID;
             INSERT INTO samples VALUES ('a', 1, '1.5', 'Good');",
        )
        .unwrap();
        assert!(prepara_migrazione(&mut c).unwrap());
        let renames = [rn("r1", "a", "b")];
        let o = apply_tag_renames_on(&mut c, &renames).unwrap();
        assert_eq!(
            o,
            TagRenameOutcome {
                applied: 0,
                deferred: true
            }
        );
        let marked: i64 = c
            .query_row("SELECT COUNT(*) FROM tag_renames_applied", [], |r| r.get(0))
            .unwrap();
        assert_eq!(marked, 0);
        drop(c);
        migra_a_lotti(&path).unwrap();
        let mut c = Connection::open(&path).unwrap();
        let o = apply_tag_renames_on(&mut c, &renames).unwrap();
        assert_eq!(o.applied, 1);
        let name: String = c
            .query_row("SELECT nome FROM tag_storico", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "b");
    }
}
