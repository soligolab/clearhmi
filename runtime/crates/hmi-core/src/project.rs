// Hot-reload (notify crate) deferred — not needed for PoC happy path.

use crate::alarm::AlarmDef;
use crate::tag::{TagDb, TagValue};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub name: String,
    pub version: String,
    /// The identity of the plant this project runs (27-11-2026). Two projects
    /// with the same `plant_id` are copies of the same plant: the deploy of one
    /// over the other keeps history, users and backups on the panel. A new
    /// project gets a new id; «Save as» keeps it or makes a new one.
    /// `None` = a project made before this field: it gets an id at the first
    /// deploy that asks, not before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plant_id: Option<String>,
}

/// One tag definition as written in project.yaml.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagDef {
    pub id: String,
    #[serde(default)]
    pub description: String,
    /// Tipo della variabile (D5, 22-09-2026): `bool`, `i8`…`i64`, `u8`…`u64`,
    /// `f32`, `f64`, `string` o `string(N)`, `datetime`; `int` e `float`
    /// restano accettati come alias di `i64` e `f64`. Vedi `hmi_core::tipo`.
    /// Decide il valore iniziale nel TagDb, la coercizione in scrittura e la
    /// larghezza che i plugin derivano.
    #[serde(default = "default_data_type")]
    pub data_type: String,
    /// Tipo dichiarato per il valore SCRITTO su questo tag, quando diverge da
    /// `data_type` (Q29). Assente = la scrittura ha lo stesso tipo della
    /// lettura, comportamento di sempre. Serve ai tag che leggono da un canale
    /// e comandano su un altro con un formato diverso (una tapparella Shelly:
    /// posizione 0-100 in lettura, "open"/"stop"/"close" in scrittura) — lo
    /// stesso genere di asimmetria che `publish_topic` già ammette per il
    /// canale, qui dichiarata anche per il tipo. Si applica a qualunque
    /// sorgente, non solo MQTT: vive qui, non dentro la configurazione di una
    /// sorgente specifica, per lo stesso motivo per cui ci vive `data_type`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_data_type: Option<String>,
    /// When true, tag samples are persisted to `datastore_id` (or the project
    /// default datastore when unset). Default false.
    #[serde(default)]
    pub history: bool,
    /// The last value survives a restart of the runtime (05-12-2026, plan
    /// `docs/archive/2026-12-05-tag-persistenti.md`): the runtime saves it in
    /// `persistent_values.json` of the project and puts it back, with its
    /// quality and timestamp, when the project opens. For values a script
    /// writes (the last cycle of a dryer, the energy at midnight). Written only
    /// when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub persistent: bool,
    /// Which datastore (by `DatastoreConfig::id`) receives this tag's samples.
    /// When None and `history` is true, uses the first configured datastore (or
    /// the built-in SQLite fallback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datastore_id: Option<String>,
    /// Minimum absolute change required to record a new sample. Prevents
    /// chatty analog tags from flooding the datastore with near-identical values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_deadband: Option<f64>,
    /// Minimum time between recorded samples (ms). Even if the value changed,
    /// samples closer than this interval are dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_min_interval_ms: Option<u64>,
    /// Python expression evaluated against a `tags` dict snapshot of the current
    /// TagDb values.  Example: `tags["motor.v"] * tags["motor.i"]`.
    /// When set the tag is read-only; writes via the API or TagWriteBus are
    /// rejected.  The expression is re-evaluated when a tag it reads changes.
    /// It runs in the sandbox and is a subset of Python: values, operators,
    /// f-strings, `tags["…"]`, assignments, `if`/`else` and calls to a fixed
    /// list of builtins (`round`, `min`, `max`, `abs`, `int`, `float`, `str`,
    /// `len`, `sum`, `format`…); no `import`, loop, function, lambda,
    /// comprehension, `+=`, `range`, `pow`, `str.format` or name starting with
    /// `_`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    /// Onda generata nativamente (T-69 Fase D): il valore è funzione PURA del
    /// tempo (`now_ms % period_ms`), ricalcolato da un supervisor dedicato a
    /// tick fisso — niente stato da ricordare tra un giro e l'altro, a
    /// differenza del contatore-tag scritto a mano che serviva prima. Come
    /// `expression`, un generatore attivo rende il tag di sola lettura.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<GeneratorSpec>,

    // ── F1, piano SCADA-widgets: il tag è la fonte di verità ────────────────
    // I widget ereditano questi valori come default (override locale sempre
    // possibile); prima erano ridichiarati su ogni oggetto e divergevano.
    /// Unità di misura ingegneristica (es. "°C", "bar"). Solo display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Cifre decimali di default per la visualizzazione.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// Scaling lineare raw→eng applicato all'INGESTIONE (`TagDb::ingest`,
    /// usato dai plugin di protocollo) e invertito sulle scritture verso il
    /// device. Vanno impostati tutti e quattro; con `raw_min == raw_max` lo
    /// scaling è ignorato. Gli altri produttori (script, tag derivati, API su
    /// tag virtuali) passano da `set()` e NON vengono scalati: producono già
    /// valori ingegneristici.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eng_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eng_max: Option<f64>,
    /// Range di visualizzazione di default per i widget (gauge, barre, trend).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_lo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_hi: Option<f64>,
    /// Ruolo minimo per SCRIVERE questo tag via API/WS (F3.1). È l'enforcement
    /// che il server può davvero garantire — il min_role degli oggetti è UX.
    /// Valori: "Viewer" | "Operator" | "Supervisor" | "Admin". Assente =
    /// regola storica (Operator+ su ogni scrittura).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_min_role: Option<String>,
    /// Limiti ingegneristici: default per le soglie visive dei widget
    /// (lo_lo/lo → alarm_low/warn_low, hi/hi_hi → warn_high/alarm_high).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_lo_lo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_lo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_hi: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_hi_hi: Option<f64>,
    /// Fase 1b (22-09-2026): il tag è un'**istanza** di un tipo struttura
    /// dichiarato in `types:`. Le foglie si raggiungono per percorso
    /// (`motore1.velocita`); scala, unità e storico vengono dal membro.
    /// Con `type_ref` `data_type` non conta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_ref: Option<String>,
    /// Il tag è un array (D8: più dimensioni, `[4]` o `[2, 3]`) di elementi
    /// `type_ref` o `data_type`. `valvole[3].stato`, `matrice[1][2]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array: Option<Vec<u32>>,
    /// The first index of each dimension of `array`, when it is not 0 (a PLC
    /// `ARRAY[5..9]` is `array: [5]`, `array_start: [5]`: the leaves are
    /// `[5]`…`[9]`). Absent = every dimension starts at 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array_start: Option<Vec<u32>>,
    /// Labels for the values of an integer tag (an enum of a PLC: `0: RED`,
    /// `1: GREEN`): the viewers show the label in place of the number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_labels: Option<std::collections::BTreeMap<i64, String>>,
    /// The history of single leaves of this instance (phase C2, 02-12-2026):
    /// leaf path relative to the tag (`ingressi.ai1`, `[2].stato`) → on or
    /// off. It wins over `history` of the member, both ways; with the tag's
    /// own `history` off, only the leaves switched on here are recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_history: Option<std::collections::BTreeMap<String, bool>>,
    /// The write role of single leaves of this instance (phase C3,
    /// 02-12-2026): leaf path relative to the tag → role. It wins over the
    /// member of the type and over the root, both ways (it can open a leaf to
    /// Viewer or close it to Supervisor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_write_roles: Option<std::collections::BTreeMap<String, String>>,
}

/// Un tipo struttura riusabile (Fase 1b): i suoi membri, con i metadati che
/// oggi stanno sul tag piatto (unità, scala, limiti, storico). Cambiarlo
/// cambia tutte le istanze — è il legame naturale con i faceplate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub members: Vec<Membro>,
}

fn vero() -> bool {
    true
}

/// Un membro di un tipo struttura: scalare (`data_type`), istanza di un altro
/// tipo (`type_ref`), e in entrambi i casi eventualmente array.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Membro {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array: Option<Vec<u32>>,
    /// As `TagDef::array_start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub array_start: Option<Vec<u32>>,
    /// As `TagDef::value_labels`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_labels: Option<std::collections::BTreeMap<i64, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eng_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eng_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_lo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_hi: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_lo_lo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_lo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_hi: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_hi_hi: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_min_role: Option<String>,
    /// Il membro entra nello storico quando la radice lo ha acceso. `false`
    /// lo esclude per tutte le istanze (proposta del maintainer, 22-09-2026).
    #[serde(default = "vero")]
    pub history: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_deadband: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_min_interval_ms: Option<u64>,
}

// ── Datastore configuration ───────────────────────────────────────────────────

/// Backend-specific connection parameters. Serialised as a discriminated union
/// using `kind` as the tag field (matches the SourceDef pattern).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DatastoreBackendConfig {
    /// Local SQLite file. `path` is relative to the project directory unless
    /// it starts with `/`. Default path: `history/historian.db`.
    Sqlite {
        #[serde(default = "default_sqlite_history_path")]
        path: String,
    },
    /// PostgreSQL (or TimescaleDB). Uses standard `sslmode` values:
    /// disable / prefer / require (default: prefer).
    Postgres {
        host: String,
        #[serde(default = "default_pg_port")]
        port: u16,
        database: String,
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
        #[serde(default = "default_pg_ssl_mode")]
        ssl_mode: String,
        /// Target schema (default "public").
        #[serde(default = "default_pg_schema")]
        schema: String,
    },
    /// Generic ODBC source (SQL Server, Oracle, etc. via unixODBC).
    /// Provide either `dsn` (from /etc/odbc.ini) or a raw `connection_string`.
    Odbc {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dsn: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection_string: Option<String>,
        /// Target table name (default "sws_samples").
        #[serde(default = "default_odbc_table")]
        table: String,
        /// Column that holds the tag identifier (default "tag_id").
        #[serde(default = "default_odbc_col_tag")]
        col_tag: String,
        /// Column that holds the numeric value (default "value").
        #[serde(default = "default_odbc_col_value")]
        col_value: String,
        /// Column for the Unix-ms timestamp (default "ts_ms").
        #[serde(default = "default_odbc_col_ts")]
        col_ts: String,
    },
}

/// A named, persistent storage destination for tag history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatastoreConfig {
    /// Unique slug used in `TagDef::datastore_id` references and API paths.
    pub id: String,
    /// Human-readable label shown in the UI.
    pub label: String,
    pub backend: DatastoreBackendConfig,
    /// Maximum samples kept per tag (ring-buffer behaviour). None = unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention_rows: Option<u64>,
    /// Maximum age in days. Samples older than this are pruned only when the
    /// maintainer triggers `POST /api/datastores/:id/purge` — there is no
    /// automatic/scheduled sweep. None = keep forever.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention_days: Option<u64>,
}

fn default_sqlite_history_path() -> String {
    "history/historian.db".into()
}
fn default_pg_port() -> u16 {
    5432
}
fn default_pg_ssl_mode() -> String {
    "prefer".into()
}
fn default_pg_schema() -> String {
    "public".into()
}
fn default_odbc_table() -> String {
    "sws_samples".into()
}
fn default_odbc_col_tag() -> String {
    "tag_id".into()
}
fn default_odbc_col_value() -> String {
    "value".into()
}
fn default_odbc_col_ts() -> String {
    "ts_ms".into()
}

impl Membro {
    /// Un membro nuovo: solo il nome. `history` nasce **acceso** come il
    /// default di serde — un `Default` derivato lo farebbe nascere spento, e
    /// un membro creato dall'import CSV sarebbe finito fuori dallo storico
    /// senza che il file dicesse niente.
    pub fn nuovo(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            data_type: None,
            type_ref: None,
            array: None,
            array_start: None,
            value_labels: None,
            unit: None,
            decimals: None,
            raw_min: None,
            raw_max: None,
            eng_min: None,
            eng_max: None,
            range_lo: None,
            range_hi: None,
            limit_lo_lo: None,
            limit_lo: None,
            limit_hi: None,
            limit_hi_hi: None,
            write_min_role: None,
            history: true,
            history_deadband: None,
            history_min_interval_ms: None,
        }
    }
}

impl TagDef {
    /// Una definizione minima: id e tipo, tutto il resto assente.
    ///
    /// Esiste perché `TagDef` ha venticinque campi e chi ne deve costruire uno
    /// (l'import CSV, i test) li scriveva tutti a mano: un campo nuovo
    /// obbligava a toccare ogni sito, e l'import CSV se n'era già dimenticato
    /// uno.
    pub fn nuovo(id: impl Into<String>, data_type: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            description: String::new(),
            data_type: data_type.into(),
            history: false,
            persistent: false,
            datastore_id: None,
            history_deadband: None,
            history_min_interval_ms: None,
            expression: None,
            generator: None,
            unit: None,
            decimals: None,
            raw_min: None,
            raw_max: None,
            eng_min: None,
            eng_max: None,
            range_lo: None,
            range_hi: None,
            write_data_type: None,
            write_min_role: None,
            limit_lo_lo: None,
            limit_lo: None,
            limit_hi: None,
            limit_hi_hi: None,
            type_ref: None,
            array: None,
            array_start: None,
            value_labels: None,
            member_history: None,
            member_write_roles: None,
        }
    }

    /// The path of a leaf relative to this tag: `motore1.ingressi.ai1` →
    /// `ingressi.ai1`, `valvole[2].stato` → `[2].stato`. The key of
    /// `member_history` (phase C2).
    pub fn percorso_relativo<'a>(&self, percorso: &'a str) -> &'a str {
        let resto = percorso.strip_prefix(self.id.as_str()).unwrap_or(percorso);
        resto.strip_prefix('.').unwrap_or(resto)
    }

    /// Initial `TagValue` to seed the TagDb with for this definition.
    /// Used at startup (`populate_tags`) and on hot-reload of newly-added tags.
    pub fn initial_value(&self) -> TagValue {
        // Un tipo che non si legge nasce float, com'è sempre stato: il
        // validatore lo segnala, il runtime non si ferma.
        self.tipo()
            .map(|t| t.valore_iniziale())
            .unwrap_or(TagValue::Float(0.0))
    }

    /// Istanza di un tipo o array: le foglie si raggiungono per percorso.
    pub fn e_composito(&self) -> bool {
        self.type_ref.is_some() || self.array.is_some()
    }

    /// Il tipo dichiarato, interpretato (alias compresi). `None` = non è un tipo.
    pub fn tipo(&self) -> Option<crate::tipo::TipoScalare> {
        crate::tipo::TipoScalare::parse(&self.data_type)
    }

    pub fn is_derived(&self) -> bool {
        self.expression.is_some()
    }

    /// Vero se un generatore d'onda è configurato e attivo. Un generatore
    /// disabilitato lascia il tag scrivibile come un virtuale qualunque.
    pub fn is_generated(&self) -> bool {
        self.generator.as_ref().is_some_and(|g| g.enabled)
    }

    /// Vero se il valore del tag è CALCOLATO (espressione o generatore
    /// attivo) e quindi non deve accettare scritture utente — usato dal
    /// guardrail runtime in `write_tag` (hmi-web) oltre che dal validatore
    /// statico.
    pub fn is_computed(&self) -> bool {
        self.is_derived() || self.is_generated()
    }
}

/// Forma d'onda generata nativamente su un tag (T-69 Fase D).
/// `enabled` è un bool semplice per questa prima versione: farlo dipendere
/// da un altro tag è complessità in più, dichiarata fuori scope per ora.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GeneratorSpec {
    /// "ramp" (dente di sega 0→1→0 istantaneo), "triangle" (0→1→0 lineare),
    /// "square" (0 per la prima metà del periodo, 1 per la seconda).
    pub shape: String,
    /// Durata di un ciclo completo, in millisecondi.
    pub period_ms: u64,
    pub min: f64,
    pub max: f64,
    #[serde(default = "default_generator_enabled")]
    pub enabled: bool,
}

fn default_generator_enabled() -> bool {
    true
}

impl GeneratorSpec {
    /// Valore del generatore al tempo `now_ms` (epoch wall-clock). Funzione
    /// PURA: nessuno stato da ricordare tra un giro e l'altro — a differenza
    /// del contatore-tag scritto a mano che serviva prima di questa fase.
    /// `period_ms == 0` è un progetto malformato (`validate.rs` lo respinge):
    /// qui torna semplicemente `min`, senza dividere per zero.
    pub fn value_at(&self, now_ms: i64) -> f64 {
        if self.period_ms == 0 {
            return self.min;
        }
        let period = self.period_ms as i64;
        let phase = now_ms.rem_euclid(period) as f64 / period as f64; // 0.0..1.0
        let frac = match self.shape.as_str() {
            "triangle" => {
                if phase < 0.5 {
                    phase * 2.0
                } else {
                    2.0 - phase * 2.0
                }
            }
            "square" => {
                if phase < 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
            // "ramp" e qualunque forma sconosciuta: dente di sega, il
            // validatore statico è il posto giusto per bocciare uno `shape`
            // scritto male, non questa funzione.
            _ => phase,
        };
        self.min + frac * (self.max - self.min)
    }
}

/// The step of the generator supervisor, in milliseconds.
pub const GENERATOR_TICK_MS: i64 = 100;

/// The next tick of the generators after `now_ms`: the next multiple of
/// [`GENERATOR_TICK_MS`] on the wall clock, never `now_ms` itself.
///
/// The ticks sit on the wall clock, not on the moment the runtime started
/// (collaudo of 27-11-2026 on the PLX800): with a free 100 ms interval a
/// triangle 0..100 with a 10 s period was sampled up to 50 ms away from its
/// peaks, and showed 1..99 until the next restart. On the wall clock, every
/// period that is a multiple of 200 ms has its peaks and zeros on a tick.
pub fn next_generator_tick(now_ms: i64) -> i64 {
    (now_ms.div_euclid(GENERATOR_TICK_MS) + 1) * GENERATOR_TICK_MS
}

#[cfg(test)]
mod generator_tests {
    use super::GeneratorSpec;

    fn spec(shape: &str) -> GeneratorSpec {
        GeneratorSpec {
            shape: shape.into(),
            period_ms: 1000,
            min: 0.0,
            max: 100.0,
            enabled: true,
        }
    }

    #[test]
    fn ramp_sale_linearmente_nel_periodo() {
        let g = spec("ramp");
        assert_eq!(g.value_at(0), 0.0);
        assert!((g.value_at(500) - 50.0).abs() < 1e-9);
        assert!((g.value_at(999) - 99.9).abs() < 1e-6);
        // Al giro successivo ricomincia da 0 (fase periodica, non un clamp).
        assert!((g.value_at(1500) - 50.0).abs() < 1e-9);
    }

    #[test]
    fn the_ticks_sit_on_the_wall_clock_and_hit_the_peaks() {
        use super::next_generator_tick;
        assert_eq!(next_generator_tick(0), 100);
        assert_eq!(next_generator_tick(1), 100);
        assert_eq!(next_generator_tick(99), 100);
        assert_eq!(next_generator_tick(100), 200);
        assert_eq!(next_generator_tick(1_795_776_037_151), 1_795_776_037_200);
        // A triangle 0..100 over 10 s, started at any moment: the ticks give
        // exactly 0 and 100.
        let g = GeneratorSpec {
            shape: "triangle".into(),
            period_ms: 10_000,
            min: 0.0,
            max: 100.0,
            enabled: true,
        };
        let mut t = next_generator_tick(1_795_776_000_037);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for _ in 0..100 {
            let v = g.value_at(t);
            lo = lo.min(v);
            hi = hi.max(v);
            t = next_generator_tick(t);
        }
        assert_eq!((lo, hi), (0.0, 100.0));
    }

    #[test]
    fn triangle_sale_e_poi_scende_nello_stesso_periodo() {
        let g = spec("triangle");
        assert_eq!(g.value_at(0), 0.0);
        assert!((g.value_at(500) - 100.0).abs() < 1e-6); // picco a metà periodo
        assert!((g.value_at(1000) - 0.0).abs() < 1e-6); // torna a 0 a fine periodo
    }

    #[test]
    fn square_e_a_gradino() {
        let g = spec("square");
        assert_eq!(g.value_at(0), 0.0);
        assert_eq!(g.value_at(499), 0.0);
        assert_eq!(g.value_at(500), 100.0);
        assert_eq!(g.value_at(999), 100.0);
    }

    #[test]
    fn periodo_zero_non_va_in_panico() {
        let mut g = spec("ramp");
        g.period_ms = 0;
        assert_eq!(g.value_at(12345), 0.0); // torna min, non divide per zero
    }
}

/// Discriminated union of all supported data source types.
///
/// `large_enum_variant`: la variante MQTT pesa ~450 byte, le altre meno della
/// metà. È configurazione — poche copie per progetto, mai in un ciclo caldo —
/// e inscatolarla vorrebbe dire cambiare ogni `match` sulle sorgenti per un
/// risparmio che non si misura.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum SourceDef {
    #[serde(rename = "modbus_tcp")]
    ModbusTcp(ModbusTcpConfig),
    #[serde(rename = "modbus_rtu")]
    ModbusRtu(ModbusRtuConfig),
    #[serde(rename = "opcua_server")]
    OpcUaServer(OpcUaServerConfig),
    #[serde(rename = "mqtt")]
    Mqtt(MqttConfig),
    #[serde(rename = "opcua_client")]
    OpcUaClient(OpcUaClientConfig),
    #[serde(rename = "homeassistant")]
    HomeAssistant(HomeAssistantConfig),
    #[serde(rename = "s7")]
    S7(S7Config),
    #[serde(rename = "enip")]
    EnIp(EnIpConfig),
    #[serde(rename = "host")]
    Host(HostConfig),
    #[serde(rename = "plx800_io")]
    Plx800Io(Plx800IoConfig),
    #[serde(rename = "logiclab")]
    LogicLab(LogicLabConfig),
    #[serde(rename = "http_probe")]
    HttpProbe(HttpProbeConfig),
    #[serde(rename = "ssh_exec")]
    SshExec(SshExecConfig),
}

/// Home Assistant integration source.
/// Connects via WebSocket + REST to a local or remote HA instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomeAssistantConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Base URL of the HA instance, e.g. `http://homeassistant.local:8123`.
    pub url: String,
    /// Long-lived access token (plain text). Use `token_env` in production.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Environment variable to read the access token from at runtime.
    /// Wins over `token` when both are set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_env: Option<String>,
    pub entities: Vec<EntityMapping>,
}

/// Maps one HA entity to a ClearHMI tag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityMapping {
    /// ClearHMI tag id to write values into.
    pub tag: String,
    /// HA entity id, e.g. `sensor.living_room_temperature`.
    pub entity_id: String,
    /// When set, read this attribute instead of the entity's main `state`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
    /// HA service domain for write-back (e.g. `light`, `switch`, `input_number`).
    /// When absent the tag is read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_domain: Option<String>,
    /// HA service name for write-back (e.g. `turn_on`, `set_value`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_service: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModbusTcpConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    pub host: String,
    #[serde(default = "default_modbus_port")]
    pub port: u16,
    /// Formato di prima del 04-10-2026 (un dispositivo per sorgente): vale solo
    /// se `devices` è vuoto. Vedi [`ModbusTcpConfig::dispositivi`].
    #[serde(
        default = "default_unit_id",
        skip_serializing_if = "e_unit_id_predefinito"
    )]
    pub unit_id: u8,
    /// Intervallo di lettura predefinito dei dispositivi del bus, in ms.
    #[serde(default = "default_poll_interval_ms")]
    pub poll_interval_ms: u64,
    /// Formato di prima: l'ordine dell'unico dispositivo.
    #[serde(default, skip_serializing_if = "OrdineModbus::e_predefinito")]
    pub ordine: OrdineModbus,
    /// Formato di prima: i registri dell'unico dispositivo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registers: Vec<RegisterMapping>,
    /// I dispositivi sul bus (04-10-2026): per un gateway, più unit id dietro
    /// lo stesso indirizzo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<DispositivoModbus>,
    /// Missed rounds a mapping may have before its tags go `Bad`; within
    /// them the last value stays, marked `Uncertain` (21-11-2026). 0 = as
    /// before: one lost reply, one round of `Bad`.
    #[serde(default, skip_serializing_if = "e_zero_u8")]
    pub tolerance_rounds: u8,
    /// Come viaggia il Modbus nel socket (01-11-2026, piano
    /// `docs/archive/2026-11-01-inverter-solarman.md`): MBAP, trama RTU nuda, o
    /// dentro un pacchetto Solarman V5.
    #[serde(default, skip_serializing_if = "TrasportoTcp::e_predefinito")]
    pub trasporto: TrasportoTcp,
    /// Il numero di serie della chiavetta Solarman: senza, non risponde.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seriale_logger: Option<u32>,
    /// Pausa minima fra due richieste, in ms: le chiavette Wi-Fi non reggono
    /// richieste attaccate.
    #[serde(default, skip_serializing_if = "e_zero_u64")]
    pub pausa_ms: u64,
    /// Quante volte si rifà una richiesta la cui risposta arriva rotta (CRC,
    /// checksum, pezzi mescolati) prima di darla per persa.
    #[serde(default, skip_serializing_if = "e_zero_u8")]
    pub tentativi: u8,
    /// Pubblica i contatori `<id>.diagnostics.timeouts`, `.bad_replies` e
    /// `.implausible` (01-11-2026): per gli allarmi su un collegamento che
    /// zoppica e per le prove di durata.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub diagnostica: bool,
    /// String tag with the address of the device (09-12-2026, power-cycle
    /// bench): when it has a text, it wins over `host`, and the session
    /// starts again when the text changes. A page can then change the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_tag: Option<String>,
    /// Ceiling of the wait between two connection attempts, in s. Default
    /// 30 s; a test bench that powers devices off and on wants 1-2 s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnect_max_s: Option<u64>,
    /// When the devices of the bus are absent by nature (the inverter at
    /// night): see [`ExpectedAbsence`]. Absent = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_absence: Option<ExpectedAbsence>,
}

/// Il trasporto di una sorgente Modbus su TCP (01-11-2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrasportoTcp {
    /// Modbus TCP vero (intestazione MBAP), porta 502.
    #[default]
    Mbap,
    /// La trama RTU, CRC compreso, nel socket: i convertitori seriale/Ethernet
    /// trasparenti.
    RtuSuTcp,
    /// La trama RTU in un pacchetto Solarman V5 (chiavette Wi-Fi degli
    /// inverter, porta 8899).
    SolarmanV5,
}

impl TrasportoTcp {
    pub fn e_predefinito(&self) -> bool {
        *self == Self::Mbap
    }
}

fn e_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn e_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// Modbus RTU (serial) source. Mirrors `ModbusTcpConfig` but uses a serial
/// device instead of a TCP address.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModbusRtuConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Serial device path, e.g. `/dev/ttyS0` or `/dev/ttyUSB0`.
    pub device: String,
    /// Baud rate, e.g. 9600, 19200, 115200.
    #[serde(default = "default_baud_rate")]
    pub baud_rate: u32,
    /// Parity: "N" (none), "E" (even), "O" (odd). Default "N".
    #[serde(default = "default_parity")]
    pub parity: String,
    /// Data bits: 7 or 8. Default 8.
    #[serde(default = "default_data_bits")]
    pub data_bits: u8,
    /// Stop bits: 1 or 2. Default 1.
    #[serde(default = "default_stop_bits")]
    pub stop_bits: u8,
    /// Formato di prima (un dispositivo per sorgente), come in TCP.
    #[serde(
        default = "default_unit_id",
        skip_serializing_if = "e_unit_id_predefinito"
    )]
    pub unit_id: u8,
    #[serde(default = "default_poll_interval_ms")]
    pub poll_interval_ms: u64,
    #[serde(default, skip_serializing_if = "OrdineModbus::e_predefinito")]
    pub ordine: OrdineModbus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registers: Vec<RegisterMapping>,
    /// Gli slave sulla linea (04-10-2026): la porta si apre una volta sola e
    /// gli slave si interrogano a turno.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<DispositivoModbus>,
    /// Missed rounds a mapping may have before its tags go `Bad`; within
    /// them the last value stays, marked `Uncertain` (21-11-2026). 0 = as
    /// before: one lost reply, one round of `Bad`.
    #[serde(default, skip_serializing_if = "e_zero_u8")]
    pub tolerance_rounds: u8,
    /// When the devices of the line are absent by nature: see
    /// [`ExpectedAbsence`]. Absent = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_absence: Option<ExpectedAbsence>,
}

/// The expected absence of a source (17-12-2026, plan
/// `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`): the hours in
/// which its devices are absent by nature, as a photovoltaic inverter at
/// night. While it holds, the source is «at rest»: it polls as usual, a
/// silence is not an error, and the tags keep the last value as `Uncertain`.
///
/// The condition is a bool tag **or** a daily window. With both, the source is
/// at rest when one of the two holds. The source reads the tag; it does not
/// write it. A tag that is missing, not `Good` or not a bool does not put the
/// source at rest: one warning too many is better than a fault kept silent.
///
/// It is on the whole source, not on one device: an inverter or a module of a
/// bench has a source of its own. Today only Modbus TCP and Modbus RTU have
/// the field; [`SourceDef::expected_absence`] is the one place that reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpectedAbsence {
    /// The bool tag that tells when the source is at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// The value of `tag` that means «at rest». Default `true`.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub when: bool,
    /// Start of the daily window, «HH:MM» local time, included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// End of the daily window, «HH:MM» local time, excluded. Before `from`
    /// = the window passes midnight; equal to `from` = never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

impl ExpectedAbsence {
    /// The tag of the condition, without the empty text the IDE can leave.
    pub fn condition_tag(&self) -> Option<&str> {
        self.tag.as_deref().map(str::trim).filter(|t| !t.is_empty())
    }

    /// The daily window, when `from` and `to` are both written and valid.
    pub fn window(&self) -> Option<crate::daily_window::DailyWindow> {
        crate::daily_window::DailyWindow::parse(self.from.as_deref()?, self.to.as_deref()?)
    }

    /// Is the source at rest now?
    ///
    /// `tag_value` is the value of the condition tag only when it is a `Good`
    /// bool; `None` in every other case (missing, `Uncertain`, `Bad`, another
    /// type). `minute_of_day` is the local time of the panel, 0…1439.
    pub fn holds(&self, tag_value: Option<bool>, minute_of_day: u16) -> bool {
        let by_tag = self.condition_tag().is_some() && tag_value == Some(self.when);
        let by_window = self.window().is_some_and(|w| w.contains(minute_of_day));
        by_tag || by_window
    }
}

/// Un dispositivo su un bus Modbus (04-10-2026). Autosufficiente: tutto quello
/// che serve a interrogarlo sta qui e niente sul bus, così una voce del futuro
/// catalogo di dispositivi noti è un `DispositivoModbus` senza `unit_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DispositivoModbus {
    #[serde(default = "default_unit_id")]
    pub unit_id: u8,
    /// Etichetta libera («inverter»).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nome: String,
    /// Da dove viene il dispositivo («marca/prodotto@versione»): lo riempirà il
    /// catalogo dei dispositivi noti; oggi solo a mano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modello: Option<String>,
    #[serde(default, skip_serializing_if = "OrdineModbus::e_predefinito")]
    pub ordine: OrdineModbus,
    /// Vuoto = quello del bus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll_interval_ms: Option<u64>,
    /// Attesa massima di una risposta, in ms.
    #[serde(
        default = "default_timeout_modbus_ms",
        skip_serializing_if = "e_timeout_modbus_predefinito"
    )]
    pub timeout_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registers: Vec<RegisterMapping>,
    /// La configurazione del modulo (configuratore, 25-10-2026): parametri che il
    /// progetto vuole così — tipo di sonda di un ingresso, tipo di un'uscita… A
    /// ogni sessione, alla prima risposta del dispositivo, il runtime li legge e
    /// **scrive solo quelli diversi**: vince il progetto, e un modulo sostituito o
    /// resettato torna configurato da solo. Ogni voce è completa — indirizzo
    /// compreso — perché il runtime non legge il catalogo: l'IDE la compila da lì.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup: Vec<ParametroSetup>,
    /// I blocchi letti con una richiesta sola (01-11-2026, piano
    /// `docs/archive/2026-11-01-inverter-solarman.md`): una mappatura che ci cade
    /// dentro si serve dal blocco e non fa una richiesta sua. Una chiavetta
    /// Solarman con ottanta richieste a giro non regge; con due sì.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocchi: Vec<BloccoModbus>,
}

/// Un intervallo di registri letto in una richiesta (01-11-2026).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloccoModbus {
    #[serde(default, skip_serializing_if = "AreaModbus::e_predefinita")]
    pub area: AreaModbus,
    /// Il primo registro.
    pub da: u16,
    /// L'ultimo registro, compreso.
    pub a: u16,
    /// Un giro su quanti: 1 = sempre; 6 con un intervallo di 10 s = un minuto,
    /// per i contatori e le temperature che non corrono.
    #[serde(default = "default_ogni", skip_serializing_if = "e_ogni_predefinito")]
    pub ogni: u32,
}

fn default_ogni() -> u32 {
    1
}

fn e_ogni_predefinito(v: &u32) -> bool {
    *v <= 1
}

/// Il testo di un registro al posto del numero (01-11-2026).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestiRegistro {
    #[serde(default, skip_serializing_if = "ModoTesti::e_predefinito")]
    pub modo: ModoTesti,
    /// Valore (o numero del bit) → testo.
    #[serde(deserialize_with = "voci_con_chiavi_tolleranti")]
    pub voci: std::collections::BTreeMap<u32, String>,
}

/// Le chiavi delle voci, numeri anche quando sono scritte come stringhe
/// (02-11-2026). Il JSON non ha chiavi numeriche, e uno YAML scritto a mano o
/// da uno script le mette spesso fra virgolette (`'0': standby`): prima la
/// sorgente intera veniva scartata per una virgoletta.
fn voci_con_chiavi_tolleranti<'de, D>(
    d: D,
) -> Result<std::collections::BTreeMap<u32, String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Chiave {
        Numero(u32),
        Testo(String),
    }
    let lette: Vec<(Chiave, String)> = {
        let m: serde_yaml::Mapping = serde::Deserialize::deserialize(d)?;
        m.into_iter()
            .map(|(k, v)| {
                let k: Chiave = serde_yaml::from_value(k).map_err(serde::de::Error::custom)?;
                let v: String = serde_yaml::from_value(v).map_err(serde::de::Error::custom)?;
                Ok((k, v))
            })
            .collect::<Result<_, D::Error>>()?
    };
    lette
        .into_iter()
        .map(|(k, v)| match k {
            Chiave::Numero(n) => Ok((n, v)),
            Chiave::Testo(t) => t.trim().parse::<u32>().map(|n| (n, v)).map_err(|_| {
                serde::de::Error::custom(format!(
                    "voce dei testi «{t}»: la chiave deve essere un numero"
                ))
            }),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModoTesti {
    /// Il registro è un'enumerazione: il testo del suo valore.
    #[default]
    Valore,
    /// Il registro è una maschera di bit: i testi dei bit accesi, separati da
    /// «; » (i registri di guasto degli inverter).
    Bit,
}

impl ModoTesti {
    pub fn e_predefinito(&self) -> bool {
        *self == Self::Valore
    }
}

/// Vedi `DispositivoModbus::setup`. Un registro holding a 16 bit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParametroSetup {
    /// Il nome del parametro nel catalogo (`tipo_sensore_ai1`): per il log.
    pub nome: String,
    /// Dove si legge.
    pub indirizzo: u16,
    /// Il valore che il progetto vuole.
    pub valore: i64,
    /// Dove si scrive, se diverso da dove si legge: sugli MCM260X i parametri
    /// letti in 2001-2100 si scrivono in 4001-4100, che salva in memoria dopo 10 s
    /// dall'ultima scrittura invece che a ogni scrittura (manuale §9.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indirizzo_scrittura: Option<u16>,
}

pub const TIMEOUT_MODBUS_MS: u64 = 3000;

/// Sul bus `unit_id` è del formato di prima: col default non si scrive, così un
/// bus con `devices` non porta un `unit_id: 1` che sembra voler dire qualcosa.
fn e_unit_id_predefinito(v: &u8) -> bool {
    *v == default_unit_id()
}

fn default_timeout_modbus_ms() -> u64 {
    TIMEOUT_MODBUS_MS
}

fn e_timeout_modbus_predefinito(v: &u64) -> bool {
    *v == TIMEOUT_MODBUS_MS
}

/// Il formato di prima del 04-10-2026 letto come un bus con un dispositivo:
/// l'**unico** punto in cui quel formato viene interpretato.
fn dispositivi_modbus(
    devices: &[DispositivoModbus],
    unit_id: u8,
    ordine: OrdineModbus,
    registers: &[RegisterMapping],
) -> Vec<DispositivoModbus> {
    if !devices.is_empty() {
        return devices.to_vec();
    }
    if registers.is_empty() {
        return Vec::new();
    }
    vec![DispositivoModbus {
        unit_id,
        nome: String::new(),
        modello: None,
        ordine,
        poll_interval_ms: None,
        timeout_ms: TIMEOUT_MODBUS_MS,
        registers: registers.to_vec(),
        setup: Vec::new(),
        blocchi: Vec::new(),
    }]
}

impl ModbusTcpConfig {
    /// I dispositivi del bus, col formato di prima letto come un dispositivo.
    pub fn dispositivi(&self) -> Vec<DispositivoModbus> {
        dispositivi_modbus(&self.devices, self.unit_id, self.ordine, &self.registers)
    }
}

impl ModbusRtuConfig {
    /// I dispositivi del bus, col formato di prima letto come un dispositivo.
    pub fn dispositivi(&self) -> Vec<DispositivoModbus> {
        dispositivi_modbus(&self.devices, self.unit_id, self.ordine, &self.registers)
    }
}

/// L'area Modbus di una mappatura (Fase 3, 04-10-2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AreaModbus {
    /// Holding register, FC3/FC6/FC16: lettura e scrittura. Il default, ed è
    /// quella di tutti i progetti di prima.
    #[default]
    Holding,
    /// Input register, FC4: sola lettura.
    Input,
    /// Coil, FC1/FC5/FC15: bit, lettura e scrittura.
    Coil,
    /// Discrete input, FC2: bit, sola lettura.
    Discrete,
}

impl AreaModbus {
    pub fn e_predefinita(&self) -> bool {
        *self == Self::Holding
    }
    /// Bit (coil, discrete) invece di registri a 16 bit.
    pub fn a_bit(&self) -> bool {
        matches!(self, Self::Coil | Self::Discrete)
    }
    pub fn scrivibile(&self) -> bool {
        matches!(self, Self::Holding | Self::Coil)
    }
}

/// Come un valore su più registri mette parole e byte. ABCD = parola alta
/// prima, byte alto prima (il Modbus «standard»); CDAB = parole scambiate;
/// BADC = byte scambiati in ogni parola; DCBA = tutto rovesciato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrdineModbus {
    #[default]
    Abcd,
    Cdab,
    Badc,
    Dcba,
}

impl OrdineModbus {
    pub fn e_predefinito(&self) -> bool {
        *self == Self::Abcd
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegisterMapping {
    /// TagId to write the value into.
    pub tag: String,
    /// Holding register start address (0-based).
    pub address: u16,
    /// Multiply the raw u16 word by this before storing. Default 1.0.
    #[serde(default = "default_scale")]
    pub scale: f64,
    /// L'area (Fase 3): holding, input, coil o discrete input.
    #[serde(default, skip_serializing_if = "AreaModbus::e_predefinita")]
    pub area: AreaModbus,
    /// Il tipo **sul filo** (catalogo dei dispositivi, 04-10-2026): `i16`,
    /// `u32`, `f32`… Se c'è, decide registri e decodifica al posto del tipo del
    /// tag, e `scale` si applica sempre (`i16` × 0.1 → 10.0 in un tag `f32`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formato: Option<String>,
    /// Un bit (0-15) di un registro → un bool. In scrittura il registro si
    /// legge, si cambia il bit e si riscrive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit: Option<u8>,
    /// La scrittura è rifiutata anche su un holding register (i registri «R»
    /// del manuale del dispositivo).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sola_lettura: bool,
    /// I limiti di plausibilità (01-11-2026): un valore fuori è un registro letto
    /// male o una mappa sbagliata, e il tag va Bad invece di finire nello storico
    /// come buono. Si guardano dopo la scala della mappatura.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Il testo al posto del numero: un'enumerazione o una maschera di bit. Il
    /// tag è una stringa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub testi: Option<TestiRegistro>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MqttConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    pub host: String,
    #[serde(default = "default_mqtt_port")]
    pub port: u16,
    #[serde(default = "default_mqtt_client_id")]
    pub client_id: String,
    pub topics: Vec<TopicMapping>,

    // ── Authentication ────────────────────────────────────────────────
    /// Plain-text password. Sits in `project.yaml` on disk — for production
    /// use `password_env` instead. The web layer masks this on GET responses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Environment variable to read the password from at runtime. Wins over
    /// `password` when both are set, so secrets stay out of the YAML.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_env: Option<String>,

    // ── Connection tuning ─────────────────────────────────────────────
    /// MQTT keep-alive interval in seconds. Default 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive_secs: Option<u16>,
    /// `false` keeps the broker-side session across reconnects. Default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clean_session: Option<bool>,
    /// QoS for subscribes/publishes when the per-topic field is unset.
    /// Accepts 0 / 1 / 2; anything else falls back to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qos: Option<u8>,

    /// TLS settings. Absent / `enabled: false` → plain TCP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<MqttTlsConfig>,

    /// Last-will message published by the broker on ungraceful disconnect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_will: Option<MqttLastWill>,

    /// When set, this source operates in Sparkplug B mode: payloads are
    /// protobuf-encoded and topics follow `spBv1.0/{group_id}/...`.
    /// Regular `topics` mapping is ignored when this is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparkplug: Option<SparkplugConfig>,

    /// When enabled, the runtime derives the wire client_id by gluing an
    /// instance-specific id to `client_id` (used as a prefix/suffix label)
    /// instead of using `client_id` literally. Avoids collisions when the
    /// same project is opened from the IDE and/or deployed to several
    /// devices against the same broker — each instance would otherwise
    /// connect with the exact same client_id and keep kicking each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_client_id: Option<RandomClientId>,

    /// Opt-in staleness guard: if no tag owned by this source updates within
    /// this many seconds, the watchdog in `SourceSupervisor` restarts it —
    /// independent of any error from the MQTT client, which may report
    /// "connected" even when a stuck/half-open session stops producing data.
    /// Off by default: MQTT is push-based with no natural reporting
    /// interval, so a guessed default would risk restarting sources that are
    /// legitimately just quiet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_silence_secs: Option<u64>,

    /// Chi sta dall'altra parte del broker (28-10-2026, piano
    /// `docs/archive/2026-10-28-chi-sta-dall-altra-parte.md`). Un broker vivo
    /// non vuol dire un Zigbee2MQTT vivo: senza questo campo la sorgente è
    /// «disponibile» finché il broker risponde; con questo, anche il topic di
    /// disponibilità deve dire vivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disponibilita: Option<DisponibilitaMqtt>,
    /// I dispositivi dietro il broker, ognuno col suo topic di disponibilità
    /// (08-11-2026, piano `docs/archive/2026-11-08-mqtt-dispositivi.md`). Una
    /// sorgente sola per tutta casa: quando una presa sparisce diventano `Bad`
    /// solo le righe che hanno `dispositivo` uguale al suo id, non tutta la
    /// sorgente. Un blocco per dispositivo, perché nella stessa sorgente
    /// Zigbee2MQTT, Tuya e Tasmota dicono «vivo» in tre modi diversi.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dispositivi: Vec<DispositivoMqtt>,
    /// Lo stato dei tag pubblicato sul broker (01-11-2026, piano
    /// `docs/archive/2026-11-01-inverter-solarman.md`, fase 5): ClearHMI come lettore
    /// unico di un dispositivo, e gli altri (Home Assistant) che leggono da qui.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pubblica: Vec<PubblicazioneMqtt>,
}

/// Una pubblicazione: dei tag su un topic (01-11-2026).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PubblicazioneMqtt {
    pub topic: String,
    /// I tag da pubblicare: un tag, una variabile intera o un suo ramo
    /// (`inverter.main`). In JSON le chiavi sono le foglie **relative** a
    /// ciascuno (`battery_soc`); un tag semplice usa il suo ultimo segmento.
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "FormatoPubblicazione::e_predefinito")]
    pub formato: FormatoPubblicazione,
    /// Il broker tiene l'ultimo messaggio per chi si collega dopo.
    #[serde(default = "vero", skip_serializing_if = "e_vero")]
    pub retain: bool,
    /// Ripubblica anche senza cambiamenti, ogni tanti ms (0 = solo quando cambia).
    #[serde(default, skip_serializing_if = "e_zero_u64")]
    pub intervallo_ms: u64,
    /// La disponibilità del dispositivo: `online`/`offline` su un topic suo,
    /// da un tag booleano (`inverter.disponibile`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disponibilita: Option<DisponibilitaPubblicata>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatoPubblicazione {
    /// Un oggetto JSON piatto, `null` dove il valore non è buono.
    #[default]
    Json,
    /// Il valore nudo di un tag solo (`23.5`, `true`, `acceso`).
    Valore,
}

impl FormatoPubblicazione {
    pub fn e_predefinito(&self) -> bool {
        *self == Self::Json
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisponibilitaPubblicata {
    pub topic: String,
    /// Il tag booleano che dice se il dispositivo risponde.
    pub tag: String,
    #[serde(default = "default_online", skip_serializing_if = "e_online")]
    pub online: String,
    #[serde(default = "default_offline", skip_serializing_if = "e_offline")]
    pub offline: String,
}

fn e_vero(v: &bool) -> bool {
    *v
}

fn default_online() -> String {
    "online".into()
}

fn default_offline() -> String {
    "offline".into()
}

fn e_online(s: &String) -> bool {
    s == "online"
}

fn e_offline(s: &String) -> bool {
    s == "offline"
}

/// Il topic che dice se l'altro capo è vivo: il «testamento» di Zigbee2MQTT
/// (`zigbee2mqtt/bridge/state`, `{"state":"online"}`), di Tasmota
/// (`tele/<x>/LWT`, `Online`), di Shelly (`<x>/online`, `true`), di ESPHome
/// (`<x>/status`, `online`). Convenzioni diverse per la stessa cosa: un topic,
/// un percorso facoltativo dentro il JSON, e il valore che vuol dire «vivo».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisponibilitaMqtt {
    pub topic: String,
    /// Il campo del JSON da leggere (`state`). Se il messaggio non è JSON si
    /// confronta il testo intero: Zigbee2MQTT prima della 1.x pubblicava
    /// `online` in chiaro, e un dispositivo può fare lo stesso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_path: Option<String>,
    /// Il valore che vuol dire vivo. Il confronto ignora maiuscole e spazi:
    /// `Online` di Tasmota e `online` di Zigbee2MQTT sono la stessa parola.
    pub vivo: String,
}

impl DisponibilitaMqtt {
    /// Il messaggio arrivato sul topic dice che l'altro capo è vivo?
    pub fn e_vivo(&self, payload: &[u8]) -> bool {
        let testo = String::from_utf8_lossy(payload);
        let letto = match (
            self.json_path.as_deref().filter(|p| !p.is_empty()),
            serde_json::from_str::<serde_json::Value>(&testo),
        ) {
            (Some(percorso), Ok(json)) => {
                let mut v = &json;
                for parte in percorso.split('.') {
                    v = &v[parte];
                }
                match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => String::new(),
                    altro => altro.to_string(),
                }
            }
            // Una stringa JSON (`"online"`) si legge senza virgolette.
            (None, Ok(serde_json::Value::String(s))) => s,
            _ => testo.into_owned(),
        };
        letto.trim().eq_ignore_ascii_case(self.vivo.trim())
    }
}

/// Il tag in cui il runtime scrive se una sorgente ha qualcuno dall'altra
/// parte. Il nome si compone **qui e solo qui**: lo usano il supervisore che
/// lo scrive, l'IDE che lo dichiara e l'allarme che lo guarda.
pub fn tag_disponibilita(sorgente: &str) -> String {
    format!("{sorgente}.disponibile")
}

/// The tag in which the runtime writes whether a source is in its expected
/// absence (17-12-2026). It exists only for a source with `expected_absence`.
/// The name is made here and only here, like [`tag_disponibilita`].
pub fn tag_expected_absence(source: &str) -> String {
    format!("{source}.expected_absence")
}

/// Un dispositivo dentro una sorgente MQTT: vedi `MqttConfig::dispositivi`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispositivoMqtt {
    /// Il nome con cui le righe della mappatura lo indicano (`presa.sandokan`).
    pub id: String,
    pub disponibilita: DisponibilitaMqtt,
}

/// Il tag di disponibilità di un dispositivo: `<sorgente>.<dispositivo>.disponibile`,
/// con l'id ridotto a minuscole, cifre e `_` (`presa.sandokan` → `presa_sandokan`),
/// perché un punto in più cambierebbe l'albero dei tag.
pub fn tag_disponibilita_dispositivo(sorgente: &str, dispositivo: &str) -> String {
    let pulito: String = dispositivo
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{sorgente}.{pulito}.disponibile")
}

/// See `MqttConfig::random_client_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RandomClientId {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub position: AffixPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AffixPosition {
    #[default]
    Suffix,
    Prefix,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MqttTlsConfig {
    /// Master switch — turning it off without removing the block keeps the
    /// rest of the config around for quick toggles during testing.
    #[serde(default)]
    pub enabled: bool,
    /// Path to a PEM-encoded CA certificate to trust. When unset, the
    /// runtime falls back to the OS native trust store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_cert_path: Option<String>,
    /// Non verificare l'identità del broker: la connessione resta cifrata,
    /// ma chiunque sia in mezzo può presentare un certificato qualsiasi.
    ///
    /// Serve perché i broker di collaudo hanno quasi sempre un certificato
    /// auto-firmato. Implementata dal 2026-08-24 (prima il runtime la
    /// registrava e validava lo stesso, senza dirlo se non nel log); quando è
    /// attiva `ca_cert_path` diventa superfluo e non viene più preteso.
    #[serde(default)]
    pub insecure_skip_verify: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MqttLastWill {
    pub topic: String,
    pub payload: String,
    /// 0 / 1 / 2 — falls back to 0.
    #[serde(default)]
    pub qos: u8,
    #[serde(default)]
    pub retain: bool,
}

/// Sparkplug B configuration. When this is attached to an `MqttConfig`,
/// the plugin subscribes to `spBv1.0/{group_id}/#` and decodes all messages
/// as Sparkplug B protobuf payloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparkplugConfig {
    /// Sparkplug B group id (e.g. "plant-a").
    pub group_id: String,
    /// Sparkplug B SCADA host id — published in STATE birth certificate.
    #[serde(default = "default_spb_host_id")]
    pub host_id: String,
    /// Metric name → ClearHMI tag id mappings.
    pub metrics: Vec<SparkplugMetricMapping>,
}

fn default_spb_host_id() -> String {
    "SWS-SCADA".to_string()
}

/// Map one Sparkplug B metric name to an ClearHMI tag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparkplugMetricMapping {
    /// Sparkplug B metric name as published by the edge node (e.g. "Pump/Speed").
    pub metric_name: String,
    /// ClearHMI tag id (e.g. "pump.speed").
    pub tag: String,
    /// When true, `PUT /api/tags/:id` sends an NCMD back to the edge node.
    #[serde(default)]
    pub writable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicMapping {
    /// TagId to write the value into.
    pub tag: String,
    /// MQTT topic to subscribe to (exact match; wildcards not handled in PoC).
    pub topic: String,
    /// Optional dot-separated JSON path. If set, the payload is parsed as JSON
    /// and the field at `json_path` is extracted (e.g. "temperature" → root.temperature).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_path: Option<String>,
    /// Optional outbound topic. When set, a `PUT /api/tags/:id` for `tag` is
    /// forwarded to this topic as a raw string payload (`true` / `42.5` / `…`).
    /// If equal to `topic`, the same channel is used for read and write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish_topic: Option<String>,
    /// Per-mapping QoS override (0 / 1 / 2). When absent, the source-level
    /// `MqttConfig::qos` is used, then 0 as the final fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qos: Option<u8>,
    /// Richiesta dello stato al collegamento: dopo le sottoscrizioni il runtime
    /// pubblica `payload` su `topic`, e il dispositivo risponde sul `topic` della
    /// riga. Serve quando il broker non conserva l'ultimo valore (`retain`
    /// spento, come Zigbee2MQTT di default): senza, dopo un riavvio il tag resta
    /// senza valore finché lo stato non cambia. Per Zigbee2MQTT: topic
    /// `<topic>/get`, payload `{"<json_path>":""}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub richiesta_stato: Option<RichiestaStato>,
    /// L'id del dispositivo (`MqttConfig::dispositivi`) a cui la riga
    /// appartiene: quando quel dispositivo è morto, il suo tag diventa `Bad`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispositivo: Option<String>,
}

/// Vedi `TopicMapping::richiesta_stato`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RichiestaStato {
    /// Topic su cui pubblicare la richiesta. Senza caratteri jolly (`+`, `#`).
    pub topic: String,
    /// Payload della richiesta, così com'è (testo o JSON).
    #[serde(default)]
    pub payload: String,
}

/// OPC-UA client source. Connects to an `opc.tcp://…` endpoint, creates a
/// subscription, and feeds the configured nodes into the `TagDb`.
///
/// The `security_policy` field accepts the canonical names from the spec
/// (`None`, `Basic256Sha256`, …). For the PoC we only validate the value
/// against the small whitelist below; the plugin maps it to the matching
/// `async_opcua::types::SecurityPolicy` variant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpcUaClientConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// e.g. `opc.tcp://10.0.1.100:4840`.
    pub endpoint_url: String,
    // Fino al 20-10-2026 il doc di questo campo diceva «PoC: only "None" is
    // wired end-to-end». Era vero quando il campo è nato e non lo è più da un
    // pezzo. Sta qui e non nel doc perché il doc finisce nello schema che
    // legge l'assistente IA (`gen_synoptic_schema.py`): lì serve la regola di
    // adesso, non la sua storia.
    /// Tutte e sei le policy sono collegate da capo a fondo: `parse_security_policy`
    /// le legge e `hmi-plugin-opcua` le applica.
    #[serde(default = "default_opcua_security_policy")]
    pub security_policy: String,
    #[serde(default)]
    pub auth: OpcUaAuth,
    /// Server-side subscription publishing interval, in milliseconds.
    #[serde(default = "default_opcua_subscription_interval_ms")]
    pub subscription_interval_ms: u64,
    /// Nodes to subscribe to. NodeId format is the canonical OPC-UA one,
    /// e.g. `ns=2;s=Machine.CycleTime` or `ns=0;i=2253`.
    #[serde(default)]
    pub nodes: Vec<OpcUaNodeMapping>,
    /// `true` = qualunque certificato del server è accettato (sconsigliato).
    /// Dal 15-10-2026 (CRA, onda 1) il default è `false`: fiducia al primo
    /// contatto (il primo certificato visto si memorizza in `opcua-pki/<id>/trusted`),
    /// poi solo quello; un certificato cambiato si conferma a mano dal trust store.
    #[serde(default)]
    pub trust_all_certs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpcUaNodeMapping {
    pub tag: String,
    pub node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// OPC-UA server — exposes ClearHMI tag values as OPC-UA Variable nodes so that
/// SCADA supervisors, MES, and historian tools can subscribe to ClearHMI directly.
/// One folder ("SWS") is created under ObjectsFolder; each mapping adds a
/// Variable node under that folder. Writes from OPC-UA clients flow into
/// TagWriteBus and are reflected in the TagDb.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpcUaServerConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// TCP port to listen on. Default 4840 (OPC-UA standard).
    #[serde(default = "default_opcua_server_port")]
    pub port: u16,
    /// Namespace URI for the ClearHMI nodes,
    /// e.g. `urn:soligolab:sws`. Default `urn:soligolab:sws`.
    #[serde(default = "default_opcua_namespace_uri")]
    pub namespace_uri: String,
    /// Tag → OPC-UA node mappings. `node_id` is the string identifier
    /// within the ClearHMI namespace (e.g. `"pump1.speed"`).
    #[serde(default)]
    pub nodes: Vec<OpcUaServerNodeMapping>,
}

/// One tag exposed as an OPC-UA Variable node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpcUaServerNodeMapping {
    /// ClearHMI tag identifier.
    pub tag: String,
    /// OPC-UA string node id within the server namespace.
    /// Defaults to the tag id when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
}

impl OpcUaServerNodeMapping {
    /// Returns the effective OPC-UA node id string (node_id or tag).
    pub fn effective_node_id(&self) -> &str {
        self.node_id.as_deref().unwrap_or(&self.tag)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpcUaAuth {
    #[default]
    Anonymous,
    UsernamePassword {
        username: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password_env: Option<String>,
    },
}

fn default_opcua_security_policy() -> String {
    "None".into()
}
fn default_opcua_subscription_interval_ms() -> u64 {
    500
}
fn default_opcua_server_port() -> u16 {
    4840
}
fn default_opcua_namespace_uri() -> String {
    "urn:soligolab:sws".into()
}

fn default_modbus_port() -> u16 {
    502
}
fn default_unit_id() -> u8 {
    1
}
fn default_poll_interval_ms() -> u64 {
    1000
}
fn default_scale() -> f64 {
    1.0
}
fn default_baud_rate() -> u32 {
    9600
}
fn default_parity() -> String {
    "N".into()
}
fn default_data_bits() -> u8 {
    8
}
fn default_stop_bits() -> u8 {
    1
}
fn default_data_type() -> String {
    "float".to_string()
}
fn default_mqtt_port() -> u16 {
    1883
}
fn default_mqtt_client_id() -> String {
    "sws-runtime".to_string()
}

// ── Siemens S7 config ─────────────────────────────────────────────────────────

fn default_s7_slot() -> u16 {
    1
}
fn default_s7_poll_ms() -> u64 {
    500
}
fn default_s7_area() -> String {
    "db".into()
}

/// Data type of a tag mapped from the S7 PLC.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum S7DataType {
    Bool,
    Byte,
    Int,
    Word,
    Dint,
    #[default]
    Real,
}

/// One tag mapping from an S7 PLC to a ClearHMI tag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S7TagMapping {
    /// ClearHMI tag id.
    pub tag: String,
    /// Memory area: "db", "m" (Merker), "i" (inputs), "q" (outputs).
    #[serde(default = "default_s7_area")]
    pub area: String,
    /// Data Block number (only for area == "db").
    #[serde(default)]
    pub db_num: i32,
    /// Byte offset within the area/DB.
    pub byte_offset: i32,
    /// Bit offset within the byte (0-7). Only used for `data_type: bool`.
    #[serde(default)]
    pub bit_offset: u8,
    /// Data type of this tag at the PLC.
    #[serde(default)]
    pub data_type: S7DataType,
    /// Optional write-back: when true, `PUT /api/tags/:id` writes back to PLC.
    #[serde(default)]
    pub writable: bool,
}

/// Siemens S7 ISO-on-TCP source (S7-300/400/1200/1500).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct S7Config {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// PLC IP address.
    pub ip: String,
    /// Porta ISO-on-TCP. Assente = 102, quella di ogni PLC Siemens. Serve quando il
    /// PLC si raggiunge attraverso un port forwarding: il laboratorio OpenPLC in
    /// podman rootless, che non pubblica porte sotto la 1024, o un NAT (20-10-2026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// CPU rack number. Usually 0.
    #[serde(default)]
    pub rack: u16,
    /// CPU slot number. 1 for S7-300/400, 0 for S7-1200/1500.
    #[serde(default = "default_s7_slot")]
    pub slot: u16,
    /// Poll interval in milliseconds.
    #[serde(default = "default_s7_poll_ms")]
    pub poll_interval_ms: u64,
    #[serde(default)]
    pub tags: Vec<S7TagMapping>,
}

// ── Host (risorse di sistema come tag) ───────────────────────────────────────

fn default_host_poll_ms() -> u64 {
    2000
}

/// Una grandezza dell'host che si può mappare su un tag.
///
/// Il container vede `/proc` e `/sys` dell'host (misurato sul TC620, 20-09-2026),
/// quindi queste letture sono quelle della macchina, non del solo processo.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HostMetric {
    /// Utilizzo CPU totale, 0-100 %.
    CpuPct,
    /// Utilizzo di un core (`param` = indice, 0-based), 0-100 %.
    CpuCorePct,
    Load1,
    Load5,
    Load15,
    MemUsedPct,
    MemUsedMb,
    MemAvailableMb,
    MemTotalMb,
    SwapUsedPct,
    /// Temperatura in °C (`param` = nome della zona, es. `cpu-thermal`).
    Temp,
    /// Spazio usato in % (`param` = mount point, es. `/var/hmi/projects`).
    DiskUsedPct,
    /// Spazio libero in GB (`param` = mount point).
    DiskFreeGb,
    /// Byte/s ricevuti (`param` = interfaccia, es. `eth0`).
    NetRxBps,
    /// Byte/s trasmessi (`param` = interfaccia).
    NetTxBps,
    /// Uptime dell'host in secondi (non quello del processo).
    UptimeS,
    /// Nome dell'host (testo).
    Hostname,
    /// Numero di serie della scheda (testo): device-tree su ARM, DMI su x86.
    SerialNumber,
    /// Modello della scheda (testo), es. `TC620-A-P3-C6`.
    Model,
}

impl HostMetric {
    /// La metrica produce testo e non un numero: il tag va dichiarato `string`.
    pub fn e_testo(self) -> bool {
        matches!(
            self,
            HostMetric::Hostname | HostMetric::SerialNumber | HostMetric::Model
        )
    }

    /// La metrica ha bisogno di un `param` per dire *quale* zona/mount/core.
    pub fn richiede_param(self) -> bool {
        matches!(
            self,
            HostMetric::CpuCorePct
                | HostMetric::Temp
                | HostMetric::DiskUsedPct
                | HostMetric::DiskFreeGb
                | HostMetric::NetRxBps
                | HostMetric::NetTxBps
        )
    }
}

/// Aggancia una grandezza dell'host a un tag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostMetricMapping {
    /// Tag ClearHMI in cui scrivere il valore.
    pub tag: String,
    pub metric: HostMetric,
    /// Quale zona/mount/interfaccia/core, per le metriche che ne hanno bisogno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
}

/// Sorgente «host»: legge le risorse di sistema e le scrive nei tag. Sola lettura.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Intervallo di lettura in millisecondi.
    #[serde(default = "default_host_poll_ms")]
    pub poll_interval_ms: u64,
    #[serde(default)]
    pub metrics: Vec<HostMetricMapping>,
}

// ── PLX800 I/O module (plan 2026-11-23-plx800-sws-e-modulo-io) ───────────────

fn default_plx800_poll_ms() -> u64 {
    100
}

/// A point of the PLX800-IO module, as PixsysOS exposes it in the shared
/// segment `/dev/shm/qmb800_registers` (interface version 1).
///
/// The names follow the public reference of the interface
/// (`docs/interface/points.md` of the OpenPLC repository): coils, discrete inputs,
/// input and holding registers, plus five points that describe the segment
/// itself and are not on the module.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Plx800Point {
    // Discrete inputs.
    In0,
    In1,
    In2,
    In3,
    In4,
    In5,
    In6,
    In7,
    /// `true` = switch ON. Pixsys convention: DIP1 OFF is RUN.
    Dip1,
    Dip2,
    Dip3,
    Dip4,
    Dip5,
    Dip6,
    /// State of the redundant-supply LED (green), read only.
    LedRedundantSupply,
    /// State of the operative-state LED (red), read only.
    LedOperativeState,
    // Coils.
    Out0,
    Out1,
    Out2,
    Out3,
    Out4,
    Out5,
    Out6,
    Out7,
    /// Effective only with `run_led_mode = 2`.
    LedRunRed,
    /// Effective only with `run_led_mode = 2`.
    LedRunGreen,
    LedError,
    LedA1Red,
    LedA1Green,
    LedA2Red,
    LedA2Green,
    /// PoE power enable: powered devices depend on it.
    PoeEn,
    // Holding registers.
    /// 0 or 1: the RUN LED belongs to the system; 2: to the application.
    RunLedMode,
    /// Bit n = 1: OUTn is in PWM.
    PwmMask,
    /// Frequency shared by OUT0..OUT3, Hz; 0 = PWM off.
    PwmFreqG0,
    /// Frequency shared by OUT4..OUT7, Hz; 0 = PWM off.
    PwmFreqG1,
    /// Duty cycle 0..1000 (0.1 % steps).
    PwmDutyOut0,
    PwmDutyOut1,
    PwmDutyOut2,
    PwmDutyOut3,
    PwmDutyOut4,
    PwmDutyOut5,
    PwmDutyOut6,
    PwmDutyOut7,
    // Input registers.
    VcapMv,
    VcapSwitchMv,
    SupplyCpuMv,
    SupplyMainMv,
    SupplySecMv,
    /// Board temperature in °C (the module gives kelvin).
    BoardTempC,
    /// Cumulative diagnostic counters of the I/O link (32 bit).
    DiagRxTotal,
    DiagRxOk,
    DiagRxErr,
    DiagTxTotal,
    DiagTxOk,
    DiagTxErr,
    // The segment itself.
    /// The image is being refreshed (its counter moved recently).
    Fresh,
    /// Successful image refreshes since the system started.
    UpdateCount,
    /// Failed image refreshes since the system started.
    FailCount,
    /// This source holds the writer lock.
    WriterActive,
    /// Someone else wrote the command after this source's last write.
    ForeignWriter,
}

impl Plx800Point {
    /// Whether the point can be commanded. Everything else is read only.
    pub fn writable(self) -> bool {
        use Plx800Point::*;
        matches!(
            self,
            Out0 | Out1
                | Out2
                | Out3
                | Out4
                | Out5
                | Out6
                | Out7
                | LedRunRed
                | LedRunGreen
                | LedError
                | LedA1Red
                | LedA1Green
                | LedA2Red
                | LedA2Green
                | PoeEn
                | RunLedMode
                | PwmMask
                | PwmFreqG0
                | PwmFreqG1
                | PwmDutyOut0
                | PwmDutyOut1
                | PwmDutyOut2
                | PwmDutyOut3
                | PwmDutyOut4
                | PwmDutyOut5
                | PwmDutyOut6
                | PwmDutyOut7
        )
    }
}

/// Binds a point of the module to a tag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plx800PointMapping {
    /// ClearHMI tag that receives the value.
    pub tag: String,
    pub point: Plx800Point,
}

/// Source `plx800_io`: the I/O module of a PLX800, read from the shared
/// segment the system publishes. Reads always; commands only with `writes`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plx800IoConfig {
    pub id: String,
    /// `false` = kept in the project but not started (see `HostConfig`).
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Read interval in milliseconds. The module refreshes every ~1 ms.
    #[serde(default = "default_plx800_poll_ms")]
    pub poll_interval_ms: u64,
    /// `true` = this source may command outputs, LEDs, PWM and PoE. It then
    /// takes the single-writer lock of the segment, and puts the outputs in
    /// their safe state when it stops. Default `false`: read only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub writes: bool,
    #[serde(default)]
    pub points: Vec<Plx800PointMapping>,
    /// What the outputs do when the source stops (13-12-2026, the hot
    /// deploy). Absent = `safe_state`.
    #[serde(default, skip_serializing_if = "OnStop::is_safe_state")]
    pub on_stop: OnStop,
}

/// What the outputs of a source do when the source stops: a save, a deploy, a
/// close of the project. At the stop of the runtime, and when the image of
/// the module has not moved for more than 5 s, the outputs go to the safe
/// state with both values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnStop {
    /// The outputs go to their safe state (off).
    #[default]
    SafeState,
    /// The outputs keep their state, and the next start of the source goes on
    /// from it. A contactor stays on also while ClearHMI does not run.
    Hold,
}

impl OnStop {
    pub fn is_safe_state(&self) -> bool {
        *self == OnStop::SafeState
    }
}

fn default_logiclab_poll_ms() -> u64 {
    100
}

fn default_logiclab_socket() -> String {
    "sws-llx-0".into()
}

/// Binds a variable of the LogicLab PLC to a tag. `symbol` is the name the
/// symbol table gives: a global (`cnt`), a local of a program (`main.swsReal`),
/// an array element (`arr[3]`). Names are not case sensitive, like LogicLab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicLabMapping {
    pub tag: String,
    pub symbol: String,
}

/// Source `logiclab`: the variables of a LogicLab PLC on the same device,
/// read from the memory of LLExec through the plugin `LLXPlugin_SwsBridge`
/// (plan docs/plans/2026-11-23-logiclab-memoria-diretta.md). Read only in
/// version 1. The names resolve against `PLC.sym.xml` at every download.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicLabConfig {
    pub id: String,
    /// `false` = kept in the project but not started (see `HostConfig`).
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Read interval in milliseconds.
    #[serde(default = "default_logiclab_poll_ms")]
    pub poll_interval_ms: u64,
    /// Name of the abstract socket of the plugin (its `sock=` parameter).
    #[serde(default = "default_logiclab_socket")]
    pub socket: String,
    /// ClearHMI may write the variables of the program (phase 2, 01-12-2026). The
    /// plugin must allow it too (`write=1`, `install.sh --writes`): with only
    /// one of the two, the source stays read only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub writes: bool,
    #[serde(default)]
    pub points: Vec<LogicLabMapping>,
}

// ── HTTP probe (plan 2026-12-09-banco-cicli-alimentazione-plx800) ────────────

fn default_http_probe_poll_ms() -> u64 {
    500
}

fn default_http_probe_timeout_ms() -> u64 {
    2000
}

/// One device that the `http_probe` source asks with an HTTP GET. The URL is
/// `url`, or the text of the tag `url_tag` (read at each request): a page can
/// then change the address. All the output tags are optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct HttpProbeTarget {
    /// Fixed URL (`https://10.0.0.10/`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// String tag with the URL. It wins over `url` when it has a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_tag: Option<String>,
    /// Bool tag: `false` = do not ask this device. Without it, always ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_tag: Option<String>,
    /// Bool: `true` while the device answers 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_tag: Option<String>,
    /// `datetime` (ms from the epoch) of the last answer 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_ok_tag: Option<String>,
    /// Duration of the last answer 200, in ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_ms_tag: Option<String>,
    /// HTTP status of the last answer; 0 = no answer (timeout, refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status_tag: Option<String>,
}

impl HttpProbeTarget {
    /// The tags that the source writes for this target.
    pub fn output_tags(&self) -> impl Iterator<Item = &String> {
        [
            &self.online_tag,
            &self.last_ok_tag,
            &self.response_ms_tag,
            &self.http_status_tag,
        ]
        .into_iter()
        .flatten()
    }
}

/// Source `http_probe`: an HTTP GET to each target, in parallel, to know if
/// the device answers. Only the status 200 is a good answer. Read only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpProbeConfig {
    pub id: String,
    /// `false` = kept in the project but not started (see `HostConfig`).
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Time between two requests to the same target, in ms.
    #[serde(default = "default_http_probe_poll_ms")]
    pub poll_interval_ms: u64,
    /// Time limit of one request, in ms.
    #[serde(default = "default_http_probe_timeout_ms")]
    pub timeout_ms: u64,
    /// `true` = refuse a certificate that is not valid. Default `false`: the
    /// devices of a test bench have self-signed certificates (`curl -k`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verify_tls: bool,
    #[serde(default)]
    pub targets: Vec<HttpProbeTarget>,
}

// ── SSH command config ───────────────────────────────────────────────────────

fn default_ssh_port() -> u16 {
    22
}

fn default_ssh_timeout_ms() -> u64 {
    15_000
}

/// One device of an `ssh_exec` source. The address is `host`, or the text of
/// the tag `host_tag` (read when the command starts).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SshExecTarget {
    /// Fixed address (`10.0.0.10` or a name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// String tag with the address. It wins over `host` when it has a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_tag: Option<String>,
    /// Bool tag: `false` = skip this device. Without it, always included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_tag: Option<String>,
    /// Bool: `true` when the last command ended with exit status 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok_tag: Option<String>,
    /// String: why the last command failed; empty after a success.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_tag: Option<String>,
}

impl SshExecTarget {
    /// The tags that the source writes for this target.
    pub fn output_tags(&self) -> impl Iterator<Item = &String> {
        [&self.ok_tag, &self.last_error_tag].into_iter().flatten()
    }
}

/// Source `ssh_exec`: a write of `true` to `command_tag` runs `command` over
/// SSH on every enabled target, in parallel (power-cycle bench, plan
/// docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md, phase 2). The
/// command tag stays `true` while the command runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshExecConfig {
    pub id: String,
    /// `false` = kept in the project but not started (see `HostConfig`).
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    pub username: String,
    /// Kept in `secrets.yaml` (see `segreti.rs`). Absent = key authentication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// The command for the remote shell, the same for each target.
    #[serde(default)]
    pub command: String,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    /// Time limit of the command on one target, connection included, in ms.
    #[serde(default = "default_ssh_timeout_ms")]
    pub timeout_ms: u64,
    /// Bool tag: a write of `true` runs the command.
    #[serde(default)]
    pub command_tag: String,
    /// `true` = do not check the host key of the targets. For a test bench
    /// whose devices are installed again and change their key. Default
    /// `false`: a new key is accepted once, a changed key is refused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accept_any_host_key: bool,
    #[serde(default)]
    pub targets: Vec<SshExecTarget>,
}

// ── EtherNet/IP (Allen-Bradley / CIP) config ─────────────────────────────────

fn default_enip_poll_ms() -> u64 {
    500
}

/// CIP data type for an EtherNet/IP tag.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EnIpDataType {
    Bool,
    Sint,
    Int,
    Dint,
    Lint,
    #[default]
    Real,
}

/// One tag mapped from an Allen-Bradley PLC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnIpTagMapping {
    /// ClearHMI tag id.
    pub tag: String,
    /// PLC tag name (e.g. "Motor_Speed" or "Program:MainProgram.Counter").
    pub plc_tag: String,
    /// CIP data type of this PLC tag.
    #[serde(default)]
    pub data_type: EnIpDataType,
    /// When true, `PUT /api/tags/:id` writes back to the PLC.
    #[serde(default)]
    pub writable: bool,
}

/// EtherNet/IP (CIP) source for Allen-Bradley ControlLogix/CompactLogix.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnIpConfig {
    pub id: String,
    /// `false` = the source is kept in the project but not started; its tags
    /// are `Bad` and `<id>.disponibile` is false (21-11-2026). Default `true`:
    /// projects written before the field do not change.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// PLC IP address (port 44818 is implied).
    pub ip: String,
    /// CIP slot number (rack/slot for ControlLogix; 0 for CompactLogix/Micro).
    #[serde(default)]
    pub slot: u8,
    /// Poll interval in milliseconds.
    #[serde(default = "default_enip_poll_ms")]
    pub poll_interval_ms: u64,
    #[serde(default)]
    pub tags: Vec<EnIpTagMapping>,
}

/// One named parameter on a `FunctionDef`. Parameters become Python globals
/// when the function runs (`FunctionDef::argomenti` adds the defaults). Default is a JSON value so we can carry the
/// natural type (bool / int / float / string) without a tagged union.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionParam {
    /// Identifier — validated server-side to match `^[A-Za-z_][A-Za-z0-9_]*$`
    /// and reject Python keywords.
    pub name: String,
    /// Used when the caller doesn't pass a value for this parameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
}

/// A reusable Python function authored at the project level. Objects on
/// the synoptic reference these by `name` (via their `on_press_fn` /
/// `on_release_fn` fields) instead of carrying inline code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDef {
    /// Stable id, generated client-side. Not the same as `name` so renames
    /// don't break object references in flight (they break only after save).
    pub id: String,
    /// Display name — also the lookup key used by the run endpoint.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Python source — capped at `MAX_FUNCTION_CODE_BYTES` at the API layer.
    pub code: String,
    #[serde(default)]
    pub params: Vec<FunctionParam>,
    /// The lowest role that may run it from a page: "Viewer" | "Operator" |
    /// "Supervisor" | "Admin", like a tag's `write_min_role`. Absent =
    /// Operator, as before (22-11-2026: «Chiudi Tutto» on the TC620 had to
    /// work for whoever stands at the screen without signing in).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_role: Option<String>,
}

impl FunctionDef {
    /// The role it takes to run it.
    pub fn role_needed(&self) -> &str {
        match self.min_role.as_deref() {
            Some(r @ ("Viewer" | "Supervisor" | "Admin")) => r,
            _ => "Operator",
        }
    }

    /// Gli argomenti con cui la funzione gira: quelli passati, più il default
    /// di ogni parametro che il chiamante non ha passato.
    ///
    /// Prima del 05-11-2026 il default non lo applicava nessuno: lo riempiva
    /// solo il pannellino di prova del viewer, mentre un pulsante passa
    /// `on_press_args ?? {}` e una cella `{}`, e la funzione finiva in
    /// `NameError` sul parametro. Un parametro senza default e non passato
    /// resta assente, com'era: aggiungerlo come `None` cambierebbe il guasto,
    /// non lo toglierebbe.
    pub fn argomenti(
        &self,
        mut passati: serde_json::Map<String, serde_json::Value>,
    ) -> serde_json::Map<String, serde_json::Value> {
        for p in &self.params {
            if let Some(d) = &p.default {
                // Un `null` passato vale come non passato: arriverebbe come la
                // stringa "null" e vincerebbe sul default.
                let manca = passati.get(&p.name).is_none_or(|v| v.is_null());
                if manca {
                    passati.insert(p.name.clone(), d.clone());
                }
            }
        }
        passati
    }
}

#[cfg(test)]
mod tests_argomenti {
    use super::*;

    #[test]
    fn il_default_riempie_solo_quello_che_manca() {
        let f = FunctionDef {
            id: "f".into(),
            name: "saluta".into(),
            description: None,
            code: String::new(),
            params: vec![
                FunctionParam {
                    name: "chi".into(),
                    default: Some("operatore".into()),
                },
                FunctionParam {
                    name: "volte".into(),
                    default: Some(2.into()),
                },
                FunctionParam {
                    name: "senza".into(),
                    default: None,
                },
            ],
            min_role: None,
        };
        assert_eq!(f.role_needed(), "Operator", "absent: Operator, as before");
        let mut g = f.clone();
        g.min_role = Some("Viewer".into());
        assert_eq!(g.role_needed(), "Viewer");
        g.min_role = Some("Qualcuno".into());
        assert_eq!(
            g.role_needed(),
            "Operator",
            "an unknown name is not a way in"
        );
        let passati = serde_json::Map::from_iter([
            ("volte".to_string(), 5.into()),
            ("chi".to_string(), serde_json::Value::Null),
        ]);
        let a = f.argomenti(passati);
        assert_eq!(
            a["chi"], "operatore",
            "il default arriva dove manca, anche su un null"
        );
        assert_eq!(a["volte"], 5, "il valore passato vince sul default");
        assert!(
            !a.contains_key("senza"),
            "senza default e non passato resta assente"
        );
    }
}

/// Hard cap on `FunctionDef::code.len()` enforced by the web layer.
pub const MAX_FUNCTION_CODE_BYTES: usize = 64 * 1024;

/// Attribution record for a user-imported SVG symbol.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomSymbolAttribution {
    pub author: String,
    pub source: String,
    pub license: String,
}

/// A user-supplied SVG symbol stored in project.yaml.
/// Rendered via `<image href>` like a vendored symbol; state badge overlaid.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomSymbol {
    /// Stable slug, generated client-side (e.g. "my_pump_v2").
    pub id: String,
    pub label: String,
    /// Absolute URL or path served by the runtime.
    #[serde(default)]
    pub url: String,
    pub attribution: CustomSymbolAttribution,
    /// F6.9 — simbolo multi-stato: markup SVG inline (alternativo a `url`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
    /// Id degli elementi SVG ricolorati con il colore dello stato corrente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colorable_ids: Option<Vec<String>>,
    /// Drawing size `[w, h]`: the SVG's `viewBox` is `0 0 w h`. Needed only by
    /// `ports`, whose coordinates are in these units (plan
    /// `docs/archive/2026-11-10-assistente-secondo-giro.md`, G3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_box: Option<[f64; 2]>,
    /// Where pipes attach, like the ports of a library symbol: the outer face
    /// of the flange, the side the pipe leaves from, the stub diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ports: Option<Vec<crate::simboli_lib::PortaLib>>,
}

impl CustomSymbol {
    /// The `symbol_id` an object uses to show this symbol.
    pub fn symbol_id(&self) -> String {
        format!("custom:{}", self.id)
    }

    /// Drawing size and ports, when the symbol has both: only then can a pipe
    /// attach to a real port instead of a side of the box.
    pub fn ports_with_view_box(&self) -> Option<([f64; 2], &[crate::simboli_lib::PortaLib])> {
        let vb = self.view_box.filter(|v| v[0] > 0.0 && v[1] > 0.0)?;
        let p = self.ports.as_deref().filter(|p| !p.is_empty())?;
        Some((vb, p))
    }
}

fn deserialize_sources_tolerant<'de, D>(d: D) -> Result<Vec<SourceDef>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize as _;
    let raw: Vec<serde_yaml::Value> = Vec::deserialize(d)?;
    let mut out = Vec::with_capacity(raw.len());
    for val in raw {
        let kind = val
            .get("kind")
            .and_then(|k| k.as_str())
            .unwrap_or("?")
            .to_string();
        let id = val
            .get("id")
            .and_then(|k| k.as_str())
            .unwrap_or("?")
            .to_string();
        match serde_yaml::from_value::<SourceDef>(val) {
            Ok(src) => out.push(src),
            // Il motivo vero, non «tipo non riconosciuto»: il 02-11-2026 una
            // virgoletta in una chiave dei testi diceva così, e il tipo era giusto.
            Err(e) => tracing::warn!(%kind, %id, "sorgente scartata, non si legge: {e}"),
        }
    }
    Ok(out)
}

/// Trigger type for a global script.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScriptTrigger {
    /// Run once when the project is loaded.
    Startup,
    /// Run every `interval_s` seconds.
    ///
    /// `interval_ms` (T-69, fase B) è additivo e vince quando presente — gli
    /// script/template esistenti restano validi senza modifiche. Serve per
    /// una cadenza più fine di 1 s (una rampa/onda che deve muoversi a
    /// decimi di secondo), che `interval_s` non può esprimere.
    ///
    /// `interval_s` ha un default (1) da quando esiste `interval_ms`: senza,
    /// uno script che vuole SOLO la cadenza fine era comunque costretto a
    /// scrivere anche `interval_s`, un valore che poi non conta perché
    /// `interval_ms` vince — l'opposto di "additivo". Trovato costruendo il
    /// template di collaudo di T-69 (`examples/banchi-di-prova/t69-collaudo`), che
    /// non caricava per questo.
    Interval {
        #[serde(default = "default_interval_s")]
        interval_s: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interval_ms: Option<u64>,
    },
    /// Run on a cron schedule (5-field: min hour day month weekday).
    Cron { schedule: String },
    /// Run when `tag` changes. `edge`: "rising", "falling", or "any" (default).
    /// Run when `tag` changes. `edge`: "rising", "falling", or "any" (default).
    TagChange {
        tag: String,
        #[serde(default = "default_edge")]
        edge: String,
    },
}

fn default_edge() -> String {
    "any".into()
}

fn default_interval_s() -> u64 {
    1
}

#[cfg(test)]
mod testi_registro_tests {
    use super::TestiRegistro;

    /// 02-11-2026: chiavi numeriche, fra virgolette (YAML scritto da uno
    /// script) e da JSON (il salvataggio dell'IDE) danno la stessa cosa.
    #[test]
    fn le_chiavi_dei_testi_si_leggono_anche_fra_virgolette() {
        let numeri: TestiRegistro = serde_yaml::from_str("voci: {0: standby, 2: running}").unwrap();
        let virgolette: TestiRegistro =
            serde_yaml::from_str("voci: {'0': standby, '2': running}").unwrap();
        let json: TestiRegistro =
            serde_json::from_str(r#"{"voci": {"0": "standby", "2": "running"}}"#).unwrap();
        assert_eq!(numeri, virgolette);
        assert_eq!(numeri, json);
        assert_eq!(numeri.voci[&2], "running");
        let e = serde_yaml::from_str::<TestiRegistro>("voci: {acceso: x}")
            .unwrap_err()
            .to_string();
        assert!(e.contains("acceso"), "{e}");
    }
}

#[cfg(test)]
mod script_trigger_tests {
    use super::ScriptTrigger;

    /// `interval_ms` da solo, senza `interval_s`, deve deserializzare — non
    /// costringere a scrivere un campo che poi non conta perché `interval_ms`
    /// vince. Prima del default questo YAML dava "missing field interval_s",
    /// che è esattamente l'errore trovato costruendo il template di collaudo
    /// di T-69.
    #[test]
    fn interval_ms_da_solo_non_richiede_interval_s() {
        let t: ScriptTrigger = serde_yaml::from_str("kind: interval\ninterval_ms: 100\n")
            .expect("deve deserializzare");
        assert_eq!(
            t,
            ScriptTrigger::Interval {
                interval_s: 1,
                interval_ms: Some(100)
            }
        );
    }
}

/// A globally-scoped Python script with a trigger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalScriptDef {
    pub id: String,
    pub trigger: ScriptTrigger,
    /// Python code. Ha a disposizione i nomi di `hmi_pyscript::NOMI_FORNITI`
    /// (`tags`, `print`, `state`, `functions`, …): un `log(msg)` non esiste.
    pub code: String,
    /// A cosa serve, per chi lo rilegge (08-11-2026, piano della logica
    /// unificata, L1): le funzioni l'avevano, gli script no. Facoltativo, e un
    /// progetto che non lo porta si legge uguale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// When false, the script is loaded but never scheduled.
    #[serde(default = "bool_true")]
    pub enabled: bool,
}

fn is_true(v: &bool) -> bool {
    *v
}

/// An LDAP / Active Directory server for the panel's users.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LdapConfig {
    #[serde(default = "bool_true")]
    pub enabled: bool,
    /// `ldaps://host:636` or `ldap://host:389` (with `starttls`).
    pub url: String,
    #[serde(default)]
    pub starttls: bool,
    /// The account that searches the directory; none = an anonymous search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_dn: Option<String>,
    /// Its password: kept in `secrets.yaml`, like every secret of a project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_password: Option<String>,
    /// The environment variable to read it from instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_env: Option<String>,
    /// Where the users are: `OU=Users,DC=example,DC=local`.
    pub user_base: String,
    /// How a user is found; `{user}` is the name typed, escaped.
    #[serde(default = "ldap_user_filter")]
    pub user_filter: String,
    /// Group → role (and zones). A user in no group listed doesn't get in.
    #[serde(default)]
    pub groups: Vec<LdapGroup>,
    #[serde(default = "ldap_timeout_ms")]
    pub timeout_ms: u64,
    /// The attribute with the name pages show (`{{user.name}}`); none =
    /// `displayName`, then `givenName`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_attribute: Option<String>,
}

/// A directory group and what its members are on the panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LdapGroup {
    /// The group's DN, as in `memberOf`.
    pub dn: String,
    /// `viewer`, `operator`, `supervisor` or `admin`.
    pub role: String,
    /// The zones its members may act on; empty = all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<String>,
}

fn ldap_user_filter() -> String {
    "(sAMAccountName={user})".into()
}

fn ldap_timeout_ms() -> u64 {
    5000
}

fn bool_true() -> bool {
    true
}

// ── Notification config ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmtpConfig {
    pub host: String,
    /// SMTP port. Defaults to 587 (STARTTLS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// "From" address, e.g. "ClearHMI Alerts <alerts@example.com>".
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Use STARTTLS (default true). Set false for plain SMTP on port 25.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starttls: Option<bool>,
}

/// Telegram Bot API channel. Sends text messages to one or more chat IDs via
/// `https://api.telegram.org/bot<token>/sendMessage`. Used both as an alarm
/// notification channel and by the `send_telegram(text)` script binding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelegramConfig {
    /// Bot token from BotFather. Secret — masked on GET like the SMTP password.
    pub bot_token: String,
    /// Destination chat IDs (numeric, or `@channelusername`). Messages go to all.
    #[serde(default)]
    pub chat_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NotificationConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smtp: Option<SmtpConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telegram: Option<TelegramConfig>,
    /// I destinatari email **di progetto** (29-09-2026): l'equivalente dei
    /// `chat_ids` di Telegram. Li usano gli allarmi in modo «progetto» e gli
    /// eventi di sistema (esito dell'aggiornamento, versione nuova).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub destinatari_email: Vec<crate::alarm::Destinatario>,
    /// Quali eventi escono su quali canali (tabella eventi × canali). Assente =
    /// i default, che riproducono il comportamento di prima.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eventi: Option<TabellaEventi>,
    /// In che lingua si scrivono email e messaggi Telegram.
    ///
    /// Una notifica **non ha uno schermo**, quindi non ha «la lingua
    /// corrente»: parte verso una casella o una chat mentre nessuno sta
    /// guardando il pannello, e la lingua scelta da un operatore sul vetro non
    /// la riguarda. Va quindi decisa nel progetto, una volta.
    ///
    /// Assente = la lingua principale della tabella (`languages.default`), che
    /// è ciò che faceva prima senza dirlo.
    ///
    /// È la **predefinita**: dal 18-09-2026 (Q57, decisione del maintainer) ogni
    /// canale può averne una propria — `notify_lang_email`,
    /// `notify_lang_telegram` — e questa vale per i canali che non la
    /// dichiarano. La risoluzione sta in `lingua_per`, in un punto solo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_lang: Option<String>,
    /// Lingua delle email, se diversa dalla predefinita. Il caso che copre è
    /// «il costruttore legge le email, la manutenzione locale legge Telegram».
    /// **Non** copre due persone sullo stesso canale in lingue diverse: il
    /// maintainer ha scelto la lingua per canale sapendolo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_lang_email: Option<String>,
    /// Lingua dei messaggi Telegram, se diversa dalla predefinita.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_lang_telegram: Option<String>,
    /// SMS e chiamate vocali con Twilio (P4, 26-10-2026; piano
    /// `docs/archive/2026-10-26-sms-voce-reperibilita.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twilio: Option<TwilioConfig>,
    /// Chi è reperibile e quando. **L'ordine è l'ordine di escalation**: si
    /// avvisa il primo di turno, poi il secondo se nessuno riconosce.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reperibili: Vec<Reperibile>,
    /// Quanti minuti aspettare un riconoscimento prima di avvisare il
    /// reperibile successivo. Assente = 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telefono_attesa_min: Option<u32>,
}

/// L'account Twilio da cui partono SMS e chiamate.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TwilioConfig {
    /// Il SID dell'**account**, che comincia sempre per `AC`.
    ///
    /// Sta nell'URL di ogni chiamata (`/2010-04-01/Accounts/<AC…>/…`) **anche
    /// quando ci si autentica con una chiave API**: la chiave dice chi sei, non
    /// su quale account stai lavorando. Metterci un `SK…` produce un URL che
    /// non esiste, e Twilio risponde 404 — il collaudo del 28-10-2026.
    pub account_sid: String,
    /// Il token dell'account: sta in `secrets.yaml`, come gli altri segreti.
    ///
    /// Serve a due cose diverse: autenticare le chiamate **verso** Twilio
    /// (quando non c'è una chiave API) e verificare la firma delle richieste
    /// che **arrivano** da Twilio. La seconda non ha alternative: Twilio firma
    /// i webhook con il token dell'account, mai con una chiave API.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub auth_token: String,
    /// Il SID di una **chiave API** (`SK…`), se si preferisce al token.
    ///
    /// È un identificatore, non un segreto: sta in chiaro come un nome utente.
    /// Il segreto che gli va insieme è `api_key_secret`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key_sid: String,
    /// Il segreto della chiave API: in `secrets.yaml`, come il token.
    ///
    /// Twilio lo mostra **una volta sola**, quando la chiave viene creata.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key_secret: String,
    /// Il numero Twilio mittente, in formato internazionale (`+39…`).
    pub numero: String,
}

impl TwilioConfig {
    /// L'utente e la password dell'autenticazione HTTP verso Twilio.
    ///
    /// La chiave API vince sul token quando c'è **tutta**: un SID senza
    /// segreto non è una credenziale, ed è il caso in cui si finisce
    /// incollando metà della cosa.
    pub fn credenziali(&self) -> (&str, &str) {
        if !self.api_key_sid.is_empty() && !self.api_key_secret.is_empty() {
            (&self.api_key_sid, &self.api_key_secret)
        } else {
            (&self.account_sid, &self.auth_token)
        }
    }
}

/// Una persona reperibile e il suo turno settimanale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reperibile {
    pub nome: String,
    /// In formato internazionale (`+39…`).
    pub telefono: String,
    /// I giorni del turno, da 1 (lunedì) a 7 (domenica). Vuoto = tutti.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub giorni: Vec<u8>,
    /// Inizio e fine della fascia, `HH:MM` nell'ora del pannello. Una fascia che
    /// finisce prima di cominciare passa la mezzanotte (`22:00`-`06:00`).
    /// Vuote = tutto il giorno.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dalle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alle: String,
}

/// Su quali canali esce un evento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanaliEvento {
    #[serde(default)]
    pub email: bool,
    #[serde(default)]
    pub telegram: bool,
    /// SMS e chiamata ai reperibili (P4, 26-10-2026). Spenti per default: un
    /// telefono che squilla di notte lo si sceglie, non lo si eredita.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sms: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub voce: bool,
}

impl CanaliEvento {
    pub const fn di(email: bool, telegram: bool) -> Self {
        Self {
            email,
            telegram,
            sms: false,
            voce: false,
        }
    }
    pub fn per(&self, canale: CanaleNotifica) -> bool {
        match canale {
            CanaleNotifica::Email => self.email,
            CanaleNotifica::Telegram => self.telegram,
            CanaleNotifica::Sms => self.sms,
            CanaleNotifica::Voce => self.voce,
        }
    }
    /// Questo evento avvisa i reperibili al telefono?
    pub fn telefono(&self) -> bool {
        self.sms || self.voce
    }
}

/// La tabella eventi × canali della scheda Notifiche (29-09-2026). Ogni riga
/// assente prende il suo default, e i default sono **ciò che succedeva
/// prima**: scatto ed escalation su email e Telegram, rientro su niente (non
/// esisteva), esito dell'aggiornamento su Telegram, versione nuova su niente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabellaEventi {
    #[serde(default = "TabellaEventi::d_scatto")]
    pub scatto: CanaliEvento,
    #[serde(default = "TabellaEventi::d_niente")]
    pub rientro: CanaliEvento,
    #[serde(default = "TabellaEventi::d_scatto")]
    pub escalation: CanaliEvento,
    #[serde(default = "TabellaEventi::d_esito")]
    pub esito_aggiornamento: CanaliEvento,
    #[serde(default = "TabellaEventi::d_niente")]
    pub versione_nuova: CanaliEvento,
}

impl TabellaEventi {
    fn d_scatto() -> CanaliEvento {
        CanaliEvento::di(true, true)
    }
    fn d_niente() -> CanaliEvento {
        CanaliEvento::di(false, false)
    }
    fn d_esito() -> CanaliEvento {
        CanaliEvento::di(false, true)
    }
}

impl Default for TabellaEventi {
    fn default() -> Self {
        Self {
            scatto: Self::d_scatto(),
            rientro: Self::d_niente(),
            escalation: Self::d_scatto(),
            esito_aggiornamento: Self::d_esito(),
            versione_nuova: Self::d_niente(),
        }
    }
}

/// I canali su cui esce una notifica. Ognuno può avere la propria lingua.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanaleNotifica {
    Email,
    Telegram,
    Sms,
    Voce,
}

impl NotificationConfig {
    /// La tabella effettiva: quella scritta, o i default.
    pub fn tabella(&self) -> TabellaEventi {
        self.eventi.clone().unwrap_or_default()
    }

    /// La lingua in cui scrivere su `canale`: quella del canale, altrimenti la
    /// predefinita delle notifiche, altrimenti `ripiego` (la lingua principale
    /// della tabella del progetto).
    ///
    /// **Un punto solo.** Prima di questa funzione la stessa catena di
    /// `unwrap_or_else` stava in tre file — il supervisore, l'apertura del
    /// progetto, la riconfigurazione a caldo — e aggiungere la lingua per
    /// canale avrebbe voluto dire toccarli tutti e tre e ricordarsi di farlo
    /// allo stesso modo.
    pub fn lingua_per(&self, canale: CanaleNotifica, ripiego: &str) -> String {
        let del_canale = match canale {
            CanaleNotifica::Email => self.notify_lang_email.as_deref(),
            CanaleNotifica::Telegram => self.notify_lang_telegram.as_deref(),
            // SMS e chiamate parlano la predefinita delle notifiche.
            CanaleNotifica::Sms | CanaleNotifica::Voce => None,
        };
        // Una stringa vuota è «non dichiarata» a OGNI livello: un `select`
        // dell'IDE che torna a «come la predefinita» scrive "" e deve cadere
        // sulla predefinita, non sul ripiego.
        fn piena(l: Option<&str>) -> Option<&str> {
            l.filter(|l| !l.trim().is_empty())
        }
        piena(del_canale)
            .or_else(|| piena(self.notify_lang.as_deref()))
            .unwrap_or(ripiego)
            .to_string()
    }
}

/// Un report programmato (P3, 26-10-2026). La finestra **finisce** quando il
/// report parte: un report del giorno alle 6 copre le 24 ore prima delle 6.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub titolo: String,
    #[serde(default)]
    pub periodo: PeriodoReport,
    /// Quando parte, cron a cinque campi. Vuoto = `PeriodoReport::cron_predefinito`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quando: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// L'intervallo delle righe dell'andamento, in minuti. Vuoto = quello del periodo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intervallo_min: Option<u32>,
    #[serde(default = "vero", skip_serializing_if = "Clone::clone")]
    pub allarmi: bool,
    /// `pdf`, `xlsx`. Vuoto = tutti e due.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formati: Vec<String>,
    /// A chi mandarlo. Vuoto = solo salvato nel progetto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub email: Vec<crate::alarm::Destinatario>,
    /// Quanti file per report tenere. Vuoto = 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conserva: Option<u32>,
    /// The look of the report (15-12-2026, plan
    /// docs/archive/2026-12-15-report-a-sezioni.md). Absent = the look of today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<ReportLook>,
    /// The sections, in the order of the document. Empty = the report of
    /// today: the statistics of `tags`, their trend table, and the alarms
    /// when `allarmi` is true.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<ReportSection>,
}

/// The look of one report.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReportLook {
    /// A PNG or JPEG file of the project, for example `assets/logo.png`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub logo: String,
    /// `#rrggbb`: the colour of the title and of the table headers.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub accent_color: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subtitle: String,
    /// `portrait` (default) or `landscape`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub orientation: String,
}

/// One section of a report. `title` empty = the default word of the type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReportSection {
    /// Min, max, mean and number of samples of each tag: the first table of
    /// the report of today.
    Statistics {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default)]
        tags: Vec<String>,
    },
    /// One measure of one tag for each row.
    Summary {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default)]
        rows: Vec<ReportSummaryRow>,
    },
    /// A chart of the tags in the period. Up to phase R2 the PDF shows its
    /// data as a table.
    Chart {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default)]
        kind: ReportChartKind,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interval_min: Option<u32>,
    },
    /// The mean of each tag for each interval: the trend table of today.
    Table {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interval_min: Option<u32>,
    },
    /// The totals and the breakdown of the energy section (phase R3).
    Energy {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
    },
    /// The alarms of the period.
    Alarms {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
    },
    /// A text written in the project.
    Text {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default)]
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportChartKind {
    #[default]
    Line,
    Bars,
}

/// One row of a summary section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportSummaryRow {
    pub tag: String,
    pub measure: ReportMeasure,
    /// For `time_above` and `time_below`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    /// The text of the row. Empty = the description of the tag.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// What a row of a summary measures in the period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportMeasure {
    Min,
    Max,
    Mean,
    Last,
    /// The last value minus the first: the energy of a cumulative counter.
    Consumption,
    MaxWithTime,
    MinWithTime,
    /// The time with the value above (below) `threshold`, in hours.
    TimeAbove,
    TimeBelow,
    /// The time with a value different from 0, in hours.
    TimeOn,
    /// One row for each day, with the maximum of that day.
    DailyMax,
}

impl ReportMeasure {
    pub fn needs_threshold(self) -> bool {
        matches!(self, Self::TimeAbove | Self::TimeBelow)
    }
}

impl ReportSection {
    /// The tags that the section reads from the history.
    pub fn tags(&self) -> Vec<&str> {
        match self {
            Self::Statistics { tags, .. } | Self::Chart { tags, .. } | Self::Table { tags, .. } => {
                tags.iter().map(String::as_str).collect()
            }
            Self::Summary { rows, .. } => rows.iter().map(|r| r.tag.as_str()).collect(),
            Self::Energy { .. } | Self::Alarms { .. } | Self::Text { .. } => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodoReport {
    Turno,
    #[default]
    Giorno,
    Settimana,
    Mese,
}

impl PeriodoReport {
    /// Quando parte se `quando` è vuoto: alla fine del periodo, alle 6.
    pub fn cron_predefinito(self) -> &'static str {
        match self {
            Self::Turno => "0 6,14,22 * * *",
            Self::Giorno => "0 6 * * *",
            Self::Settimana => "0 6 * * 1",
            Self::Mese => "0 6 1 * *",
        }
    }
    /// L'intervallo delle righe se `intervallo_min` è vuoto, in minuti.
    pub fn passo_predefinito_min(self) -> u32 {
        match self {
            Self::Turno => 15,
            Self::Giorno => 60,
            Self::Settimana | Self::Mese => 24 * 60,
        }
    }
}

impl ReportDef {
    /// The sections that the report writes. Without `sections` they are the
    /// three tables of the report before 15-12-2026.
    pub fn effective_sections(&self) -> Vec<ReportSection> {
        if !self.sections.is_empty() {
            return self.sections.clone();
        }
        let mut out = vec![
            ReportSection::Statistics {
                title: String::new(),
                tags: self.tags.clone(),
            },
            ReportSection::Table {
                title: String::new(),
                tags: self.tags.clone(),
                interval_min: self.intervallo_min,
            },
        ];
        if self.allarmi {
            out.push(ReportSection::Alarms {
                title: String::new(),
            });
        }
        out
    }
    /// Every tag that the report reads, without repeats, in order.
    pub fn all_tags(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in self.effective_sections() {
            for t in s.tags() {
                if !out.iter().any(|x| x == t) {
                    out.push(t.to_string());
                }
            }
        }
        out
    }
    pub fn formati_effettivi(&self) -> Vec<&str> {
        if self.formati.is_empty() {
            vec!["pdf", "xlsx"]
        } else {
            self.formati.iter().map(String::as_str).collect()
        }
    }
    pub fn cron(&self) -> &str {
        if self.quando.trim().is_empty() {
            self.periodo.cron_predefinito()
        } else {
            &self.quando
        }
    }
}

/// The panel a project remembers: its address and the user that entered,
/// without the password (`username` empty = no user).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastDevice {
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
}

impl LastDevice {
    /// `http(s)://` and sensible lengths: the address ends up in a dialog.
    pub fn validate(&self) -> Result<(), String> {
        let url = self.url.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("url must start with http:// or https://".into());
        }
        if url.len() > 512 || self.username.len() > 128 {
            return Err("url or username too long".into());
        }
        if url.chars().any(char::is_whitespace) || self.username.chars().any(char::is_control) {
            return Err("invalid characters in url or username".into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Project {
    pub meta: ProjectMeta,
    /// I tipi struttura riusabili (Fase 1b). Vuoto nei progetti di prima:
    /// `skip_serializing_if` evita di toccare i loro `project.yaml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<TypeDef>,
    #[serde(default)]
    pub tags: Vec<TagDef>,
    /// Tolerant deserialization: unknown `kind` values are skipped with a
    /// warning so a project.yaml written by a newer binary still loads on
    /// an older one (forward-compat). New source kinds added in future
    /// releases won't brick existing installations.
    #[serde(default, deserialize_with = "deserialize_sources_tolerant")]
    pub sources: Vec<SourceDef>,
    #[serde(default)]
    pub alarms: Vec<AlarmDef>,
    #[serde(default)]
    pub functions: Vec<FunctionDef>,
    #[serde(default)]
    pub custom_symbols: Vec<CustomSymbol>,
    /// I simboli disegnati nel progetto (`prj:<slug>`): una descrizione che
    /// `simboli_prj::compila` trasforma nello stesso SVG a strati della
    /// libreria, con bocche, parti vive e stile del progetto. L'SVG non si
    /// salva: si ricompila, e così resta sempre conforme a chi lo legge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simboli: Vec<crate::simboli_prj::Descrizione>,
    /// Named persistent storage backends for tag history. When empty, the
    /// runtime falls back to a built-in SQLite file under `<project>/history/`.
    #[serde(default)]
    pub datastores: Vec<DatastoreConfig>,
    #[serde(default)]
    pub global_scripts: Vec<GlobalScriptDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications: Option<NotificationConfig>,
    /// The panel's users from a company directory (plan
    /// `2026-11-21-p6-2fa-e-ldap`): operators sign in with their domain
    /// account, the role comes from their group. The local users of
    /// `users.yaml` stay, and win on the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ldap: Option<LdapConfig>,
    /// I report programmati (P3, 26-10-2026): PDF ed Excel con le tabelle dello
    /// storico e gli allarmi del periodo, salvati nel progetto e mandati per
    /// email. Piano `docs/archive/2026-10-26-report-programmati.md`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reports: Vec<ReportDef>,
    /// The energy of the plant (05-12-2026, plan
    /// `docs/plans/2026-11-01-gestione-energia.md`): grid, production, storage
    /// and the tree of the consumers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<EnergyConfig>,
    /// Le sorgenti di questo progetto non le ha ancora guardate nessuno.
    ///
    /// Lo mette a `true` la creazione **da template**, e lo toglie l'utente
    /// confermando dalla scheda Sorgenti. Finché è acceso il runtime non le
    /// avvia: un template porta gli indirizzi dell'esempio, e su un'altra rete
    /// quegli indirizzi o non esistono — e il runtime ci si ostina contro — o,
    /// peggio, esistono e sono di qualcun altro.
    ///
    /// Q58, decisa dal maintainer il 17-09-2026. La regola R5 del parco
    /// template (`examples/templates/README.md`) impedisce a un template di
    /// *portare* una rete vera; questo impedisce al progetto che ne nasce di
    /// *collegarsi* prima che una persona abbia guardato dove.
    ///
    /// **Per progetto e non per sorgente**, per la stessa ragione per cui
    /// `sola_lettura()` sta in un punto solo: la granularità che conta è
    /// «questo progetto viene da un template e nessuno ha ancora controllato
    /// gli indirizzi», non la singola sorgente. Otto flag in otto strutture di
    /// configurazione sarebbero otto occasioni di dimenticarne una.
    ///
    /// `#[serde(default)]` → i progetti che esistono già partono da `false`,
    /// cioè si comportano esattamente come prima.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sorgenti_da_rivedere: bool,
    /// Il progetto è appena nato vuoto da «Nuovo progetto» e nessuno ha ancora
    /// scelto misura, sfondi, motore e cornice (piano dell'impostazione
    /// iniziale, 08-11-2026): l'IDE apre da sé la finestra «Impostazioni
    /// progetto» e la chiusura lo spegne.
    ///
    /// **Su disco e non nel browser** perché nel cloud aprire un progetto
    /// ricarica la pagina; **acceso solo su richiesta** di `NuovoProgetto`
    /// (`CreateProjectRequest::impostazione_iniziale`), così i progetti vuoti
    /// creati via API — gli e2e, gli script — non trovano una finestra che li
    /// blocca. Stesso disegno di `sorgenti_da_rivedere`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub impostazione_iniziale: bool,
    /// Version of the runtime that last wrote this file (`runtime_version()`).
    /// Informational only — used by the IDE to warn when a project on disk was
    /// saved by a different runtime build and offer a one-click re-save.
    /// `None` on projects written before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_by: Option<String>,
    /// Project-level language table for translating the messages the author
    /// writes into synoptic objects. Purely client-side (the viewer resolves
    /// `{{token}}` references); the runtime only persists it. See T-40.
    #[serde(default)]
    pub languages: LanguageTable,
    /// Project-wide page sizing/scaling mode + home page. `None` = legacy
    /// behavior = equivalent to `Fixed` (every project authored before this
    /// field existed already has literal per-page width/height).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_layout: Option<PageLayoutConfig>,
    /// Come si comporta lo schermo del pannello (12-11-2026, piano Tiny TY):
    /// per ora quante volte al secondo si ridisegna. `None` = i predefiniti.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pannello: Option<PannelloConfig>,
    /// The device control panel (plan `docs/archive/2026-11-13-pannello-di-controllo.md`):
    /// whether the runtime gesture and the synoptic action open it, and the
    /// project's service PIN. `None` = enabled, with the device's initial PIN.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_panel: Option<ControlPanelConfig>,
    /// The last panel the IDE was connected to with this project open (plan
    /// `docs/archive/2026-11-20-dispositivo-ricordato-per-progetto.md`). On open
    /// the IDE asks whether to reconnect to it. Never the password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_device: Option<LastDevice>,
    /// Lo stile dei simboli del progetto (Fase 4 del piano
    /// docs/archive/2026-10-14-motore-simboli-lib.md): colori di stato, colori dei
    /// materiali della libreria, volume e contorno, animazioni. Ogni campo
    /// assente vale il predefinito; un oggetto può sovrascriverli. `None` = tutto
    /// predefinito, cioè l'aspetto che i simboli avevano prima che esistesse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol_style: Option<StileSimboliProgetto>,
    /// The object style of the project (plan
    /// `docs/plans/2026-10-30-stile-grafico-di-progetto.md`): one named style
    /// for all the object types. `None` = `classic`. The tables and the rule
    /// are in `object_style.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_style: Option<ObjectStyle>,
    /// Le regole di contesto per l'IA (04-11-2026, piano
    /// `docs/archive/2026-11-04-un-modello-per-ogni-scopo.md`): che impianto è, e
    /// cosa ogni scopo deve sapere. Stanno **nel progetto** perché descrivono
    /// l'impianto e viaggiano con lui; le chiavi e la scelta dei modelli no,
    /// quelle sono dell'installazione.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<RegoleIa>,
    /// Target di rendering del progetto: `None` = legacy/default = Web (ogni
    /// progetto creato prima di questo campo è implicitamente web). Guida
    /// il wizard di creazione progetto e il filtro della palette oggetti
    /// nell'editor (`docs/adr/0002-lvgl-rendering-engine.md`) — non ha
    /// alcun effetto sul runtime/sui protocolli, che restano identici per
    /// ogni target (vedi ADR 0002, "protocolli già tutti disponibili").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<ProjectTarget>,
    /// Override per-progetto dell'intervallo di auto-backup (minuti). `None`
    /// = eredita il default di processo (`--auto-backup-interval-minutes`,
    /// 0 = disabilitato). `Some(0)` disabilita esplicitamente l'auto-backup
    /// per questo progetto anche se il processo lo ha abilitato globalmente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_backup_interval_minutes: Option<u64>,
    /// Override per-progetto di quanti auto-backup tenere (i più vecchi
    /// vengono potati dopo ogni scatto). `None` = eredita il default di
    /// processo (`--auto-backup-retention`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_backup_retention: Option<u64>,
    /// L'ora del giro notturno di ritenzione dei datastore, `"HH:MM"` nell'ora locale
    /// del dispositivo. Assente = le 03:00. Sta nel progetto (decisione del
    /// maintainer, 20-10-2026): viaggia col deploy, e tutti i pannelli di quel
    /// progetto puliscono alla stessa ora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ritenzione_ora: Option<String>,
    /// The tag renames that the history must follow (plan
    /// `docs/archive/2026-11-27-cambio-di-nome-del-progetto.md`, part C). The
    /// runtime applies each entry once, in order, when it opens the project.
    /// The history database keeps the ids that it applied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_renames: Vec<TagRename>,
}

/// One tag rename that the history follows: the samples of `from` go to `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagRename {
    /// Unique in the project. The history database records it when it applies
    /// the entry, so that the entry applies one time only.
    pub id: String,
    pub from: String,
    pub to: String,
}

/// Motore di rendering a cui è destinato il progetto.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectTargetKind {
    /// SPA React/SVG nel browser — il target di sempre, nessun cambiamento.
    Web,
    /// Motore LVGL, output su framebuffer/DRM diretto.
    ///
    /// Implementato e provato sul WP630 (`--backend drm`, Q19 decisa il
    /// 2026-08-25). Sui pannelli con Weston attivo non è la strada normale —
    /// il compositore è già DRM master — ma su hardware senza compositore sì.
    LvglFramebuffer,
    /// Motore LVGL come client del compositore.
    ///
    /// È la strada usata sui pannelli Pixsys, via **XWayland** (`SDL_VIDEODRIVER=x11`):
    /// il percorso Wayland nativo va in SIGSEGV su questo hardware, vedi Q14.
    LvglWayland,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTarget {
    pub kind: ProjectTargetKind,
    // `framebuffer_device` c'era fino al 08-11-2026: si chiedeva alla creazione
    // e non lo leggeva nessuno (il device lo sceglie il viewer, `--drm-device`).
    // I progetti che lo portano ancora si leggono uguale: serde ignora il campo.
}

/// How synoptic pages are sized and scaled at runtime.
/// - `Fixed`: page has a literal width/height matching a known target device;
///   the viewer renders it 1:1 (no scaling) — a window/screen mismatch shows
///   scrollbars or empty margin, never distortion or cropping.
/// - `Ratio`: the project picks an aspect ratio (e.g. "16:9"); pages use a
///   standard reference resolution for that ratio, and the viewer scales to
///   fit the real screen while preserving proportions (letterbox).
/// - `Fluid`: no nominal page size at all; content draws literally into
///   whatever viewport is available (1 design unit = 1 real pixel), no
///   scaling, no guaranteed cross-viewport layout.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PageSizeMode {
    Fixed,
    Ratio,
    Fluid,
}

/// Un nodo dell'albero delle pagine: l'id di una pagina e i suoi figli, in
/// ordine. `children` vuoto non si scrive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageTreeNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<PageTreeNode>,
}

/// Le regole di contesto dell'IA, nel progetto (`project.yaml`, `ai`).
///
/// Testo libero, mandato al modello **dopo** il prompt del prodotto e sotto la
/// regola che non lo scavalca: un progetto può arrivare da chiunque.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegoleIa {
    /// Che impianto è, in una riga.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impianto: Option<String>,
    #[serde(default, skip_serializing_if = "RegoleIaPerScopo::vuote")]
    pub regole: RegoleIaPerScopo,
}

/// Una regola per ogni scopo, più quelle che valgono per tutti.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegoleIaPerScopo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generali: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistente: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simboli: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traduzione: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfondi: Option<String>,
}

impl RegoleIaPerScopo {
    pub fn vuote(&self) -> bool {
        *self == Self::default()
    }

    /// La regola di uno scopo per nome (`assistente`, `simboli`, …).
    pub fn di(&self, scopo: &str) -> Option<&str> {
        match scopo {
            "generali" => self.generali.as_deref(),
            "assistente" => self.assistente.as_deref(),
            "simboli" => self.simboli.as_deref(),
            "traduzione" => self.traduzione.as_deref(),
            "sfondi" => self.sfondi.as_deref(),
            _ => None,
        }
        .map(str::trim)
        .filter(|s| !s.is_empty())
    }
}

/// Il tetto di lunghezza di ogni campo delle regole IA: entrano in ogni
/// chiamata, e costano.
pub const REGOLE_IA_MAX: usize = 4000;

impl RegoleIa {
    /// Il testo da dare al modello per uno scopo: impianto, regole generali e
    /// quelle dello scopo. `None` se non c'è niente da dire.
    pub fn per_scopo(&self, scopo: &str) -> Option<String> {
        let mut pezzi = Vec::new();
        if let Some(i) = self
            .impianto
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            pezzi.push(format!("Impianto: {i}"));
        }
        if let Some(g) = self.regole.di("generali") {
            pezzi.push(g.to_string());
        }
        if let Some(r) = self.regole.di(scopo) {
            pezzi.push(r.to_string());
        }
        (!pezzi.is_empty()).then(|| pezzi.join("\n\n"))
    }

    /// I campi troppo lunghi, con la loro lunghezza in caratteri.
    pub fn troppo_lunghi(&self) -> Vec<(&'static str, usize)> {
        let r = &self.regole;
        [
            ("impianto", self.impianto.as_deref()),
            ("generali", r.generali.as_deref()),
            ("assistente", r.assistente.as_deref()),
            ("simboli", r.simboli.as_deref()),
            ("traduzione", r.traduzione.as_deref()),
            ("sfondi", r.sfondi.as_deref()),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k, v.chars().count())))
        .filter(|(_, n)| *n > REGOLE_IA_MAX)
        .collect()
    }
}

/// The object style of a project (`project.yaml`, `object_style`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ObjectStyle {
    /// One of `object_style::names()`. An unknown name draws as `classic`.
    pub name: String,
}

/// Lo stile dei simboli a livello di progetto (`project.yaml`, `symbol_style`).
///
/// Precedenza, la stessa su web e pannello: **oggetto → progetto → predefinito**
/// (la tabella `tests/fixtures/colori-predefiniti.json` per i colori di stato, il
/// manifesto della libreria per i materiali). La regola è in
/// `tests/fixtures/stile-effettivo.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StileSimboliProgetto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_off_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_on_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_alarm_color: Option<String>,
    /// Materiale della libreria → colore (`#rrggbb`). Solo quelli cambiati.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub materials: std::collections::BTreeMap<String, String>,
    /// 0 = piatto, 100 = il volume del disegno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
    /// Fattore sullo spessore del contorno del disegno (1 = com'è).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_width: Option<f64>,
    /// Secondi per giro dei rotori, se l'oggetto non dice il suo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin_s: Option<f64>,
    /// Periodo del lampeggio per voce di `symbol_states`, in ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blink_ms: Option<f64>,
    /// Transizione del livello, in ms (0 = a scatto).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_transition_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageLayoutConfig {
    pub size_mode: PageSizeMode,
    /// Aspect ratio label ("16:9" / "4:3" / "21:9" / "1:1" / "custom"). Only
    /// meaningful when `size_mode == Ratio`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<String>,
    /// Id of the page the viewer opens by default (and the kiosk auto-rotate
    /// cycle restarts from). `None` = fall back to the first page allowed by
    /// the operator's zones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_page_id: Option<String>,
    /// Viewer a schermo pieno: nasconde la barra di navigazione e la fascia
    /// allarmi, così sul pannello si renderizza solo l'area della pagina. Gli
    /// allarmi attivi compaiono sovrapposti. Non riguarda l'header dell'IDE.
    /// `Option` + `skip_serializing_if` per non toccare i project.yaml
    /// esistenti che non hanno il campo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_viewer_chrome: Option<bool>,
    /// The «Test functions» button (🧪) of the viewer, bottom left: a tool to
    /// run a project function by hand. Off when absent (05-12-2026): before,
    /// every page of a project with a function showed it to every operator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_function_tester: Option<bool>,
    /// Id della pagina di boot «abilitata» (T-72): quella che il deploy installa
    /// come immagine di avvio del pannello. Una sola, per costruzione — gemello
    /// di `home_page_id`. `None` = nessuna: il deploy non tocca l'immagine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_page_id: Option<String>,
    /// Formato predefinito di progetto (T-72 F3): le pagine nuove — sinottiche o
    /// di boot — nascono con queste misure e questo sfondo. Tutti opzionali; lo
    /// riempie la prima impostazione esplicita di una pagina. Il runtime non li
    /// legge: contano le misure scritte su ogni pagina (materializzate), non
    /// queste — altrimenti web e LVGL potrebbero divergere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_background_dark: Option<String>,
    /// Gerarchia e ordine delle pagine. Assente = elenco piatto in ordine
    /// alfabetico (come prima): chi lo legge lo riconcilia con le pagine che
    /// esistono (`page_tree::riconcilia`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_tree: Option<Vec<PageTreeNode>>,
    /// La cornice delle pagine che non ne dichiarano una (15-10-2026,
    /// `hmi-web/src/cornici.rs`). Assente = nessuna.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cornice_predefinita: Option<String>,
    /// Il dispositivo scelto per il formato predefinito (l'etichetta del preset,
    /// es. «WP630 …»), 08-11-2026. Più preset hanno la stessa risoluzione, e
    /// dalla sola misura l'IDE riapriva un WP630 come «Full HD 16:9». Solo
    /// informativo: contano `default_width`/`default_height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispositivo: Option<String>,
    /// How the panel is mounted for this project. Absent = landscape. A
    /// portrait project has pages taller than wide, and the viewer that owns
    /// the glass turns the picture 90° (plan
    /// `docs/archive/2026-11-15-rotazione-dello-schermo.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
}

impl PageLayoutConfig {
    /// Is this project portrait? See [`is_portrait`].
    pub fn is_portrait(&self) -> bool {
        is_portrait(self.orientation, self.default_width, self.default_height)
    }
}

/// Is a project portrait? `orientation` says it. Without it, a page higher
/// than wide is portrait (27-11-2026): a copy made with «Change resolution»
/// had 600×1024 and no `orientation`, and the deploy did not ask for the
/// rotation. Landscape is written as the absence of the field, so a missing
/// field alone does not mean landscape. Every reader of the orientation
/// (deploy, panel, viewer) uses this function, so they agree.
pub fn is_portrait(
    orientation: Option<Orientation>,
    default_width: Option<f64>,
    default_height: Option<f64>,
) -> bool {
    match orientation {
        Some(o) => o == Orientation::Portrait,
        None => matches!(
            (default_width, default_height),
            (Some(w), Some(h)) if w > 0.0 && h > w
        ),
    }
}

/// The orientation a project is drawn for. Portrait: the panel turned 90°
/// clockwise, its left side at the top (maintainer, 15-11-2026); the other way
/// round is the device's own 180° setting.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
}

/// Le impostazioni dello schermo del pannello, nel progetto: viaggiano col
/// deploy (decisione del maintainer del 12-11-2026, piano
/// `docs/archive/2026-10-30-sws-lvgl-sul-tiny-ty.md`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PannelloConfig {
    /// Fotogrammi al secondo dei viewer, LVGL e web: quante volte al più si
    /// ridisegna. Assente = [`PannelloConfig::FPS_PREDEFINITI`]. Fino al
    /// 12-11-2026 il viewer LVGL andava a 60, e sul Tiny TY (un core) un
    /// grafico trascinato col dito prendeva il 93 % della CPU.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    /// La luce dello schermo, in percento ([`Self::LUCE_MIN`]-100). Assente =
    /// ClearHMI non la tocca. Luce, riposo e beep (13-11-2026, decisione del
    /// 12-11: «gestire tutto da ClearHMI») valgono solo sui pannelli dove
    /// l'installazione dà al viewer la retroilluminazione e il cicalino — oggi
    /// i Tiny TY; altrove non fanno niente.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub luminosita: Option<u8>,
    /// The dimmed brightness, in percent of the maximum like `luminosita`
    /// (1-100, below it). Absent = 15 % of the normal brightness. Asked by the
    /// maintainer on 13-11-2026: «manca la % a cui portare la luminosità
    /// dimmerata».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimmed_brightness: Option<u8>,
    /// Dopo quanti minuti senza tocchi lo schermo si oscura. Assente = mai.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oscura_dopo_min: Option<u32>,
    /// Dopo quanti minuti senza tocchi lo schermo si spegne. Assente = mai.
    /// Il primo tocco riaccende senza premere quello che c'è sotto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spegni_dopo_min: Option<u32>,
    /// Il beep al tocco. Assente = nessun beep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beep: Option<BeepTocco>,
}

/// Il beep a ogni tocco dello schermo, sul cicalino del pannello.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct BeepTocco {
    /// La nota, in hertz.
    pub frequenza_hz: u32,
    /// Quanto dura, in millisecondi.
    pub durata_ms: u32,
    /// Il volume in percento: sul PWM è il duty, e il 100 % è la metà del
    /// periodo (un'onda quadra piena).
    pub volume: u8,
}

impl Default for BeepTocco {
    /// Quello che `rc.local` del Tiny TY fa all'avvio, 1 kHz a metà duty, ma
    /// breve: è un clic, non un allarme.
    fn default() -> Self {
        Self {
            frequenza_hz: 1000,
            durata_ms: 30,
            volume: 100,
        }
    }
}

/// The device control panel settings carried by the project. Disabling it
/// removes the runtime gesture and the synoptic action; the window shown when
/// ClearHMI starts stays, because it is the way back for a device left without a
/// network (TY570, 13-11-2026).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ControlPanelConfig {
    /// The master switch, as it always was: off, and neither the gesture nor
    /// the synoptic button open the panel. The two below split it (maintainer,
    /// 15-11-2026: «una per la gesture e una per il bottone messo nel
    /// sinottico»); a project that only knows `enabled` behaves as before.
    #[serde(default = "bool_true")]
    pub enabled: bool,
    /// The finger held in the corner opens the panel.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub gesture_enabled: bool,
    /// The synoptic button (`open_control_panel`) opens the panel.
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub button_enabled: bool,
    /// argon2 hash of the service PIN. `None` = the device's initial PIN (the
    /// low six hex digits of the MAC of `eth0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_hash: Option<String>,
    /// Whether the device may have a corner that reboots it when held. The
    /// corner itself, its time and its size are the device's (maintainer,
    /// 15-11-2026: from the project «solo spegnerlo»).
    #[serde(default = "bool_true", skip_serializing_if = "is_true")]
    pub reboot_corner_enabled: bool,
}

impl Default for ControlPanelConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            gesture_enabled: true,
            button_enabled: true,
            pin_hash: None,
            reboot_corner_enabled: true,
        }
    }
}

impl ControlPanelConfig {
    /// Whether the gesture opens the panel: the master and its own switch.
    pub fn gesture(&self) -> bool {
        self.enabled && self.gesture_enabled
    }

    /// Whether the synoptic button opens the panel.
    pub fn button(&self) -> bool {
        self.enabled && self.button_enabled
    }
}

impl PannelloConfig {
    pub const FPS_PREDEFINITI: u32 = 20;
    pub const FPS_MIN: u32 = 1;
    pub const FPS_MAX: u32 = 60;
    /// Sotto il 5 % su molti schermi la luce è già spenta: chi vuole lo schermo
    /// buio usa lo spegnimento a riposo, che si riaccende al tocco.
    pub const LUCE_MIN: u8 = 5;
    /// Un giorno: oltre, un tempo di riposo è un errore di battitura.
    pub const RIPOSO_MAX_MIN: u32 = 24 * 60;
    pub const BEEP_HZ: std::ops::RangeInclusive<u32> = 100..=10_000;
    pub const BEEP_MS: std::ops::RangeInclusive<u32> = 5..=1_000;

    /// Il primo valore fuori dai limiti, detto in parole. Un valore sbagliato
    /// si rifiuta (400) invece di riportarlo nei limiti in silenzio.
    pub fn valida(&self) -> Result<(), String> {
        if let Some(f) = self.fps {
            if !(Self::FPS_MIN..=Self::FPS_MAX).contains(&f) {
                return Err(format!(
                    "fps {f} fuori da {}-{}",
                    Self::FPS_MIN,
                    Self::FPS_MAX
                ));
            }
        }
        if let Some(l) = self.luminosita {
            if !(Self::LUCE_MIN..=100).contains(&l) {
                return Err(format!("luminosita {l} fuori da {}-100", Self::LUCE_MIN));
            }
        }
        if let Some(d) = self.dimmed_brightness {
            if !(1..=100).contains(&d) {
                return Err(format!("dimmed_brightness {d} outside 1-100"));
            }
            if self.luminosita.is_some_and(|l| d >= l) {
                return Err(format!(
                    "dimmed_brightness ({d}) must be below luminosita ({})",
                    self.luminosita.unwrap_or_default()
                ));
            }
        }
        for (nome, v) in [
            ("oscura_dopo_min", self.oscura_dopo_min),
            ("spegni_dopo_min", self.spegni_dopo_min),
        ] {
            if let Some(m) = v {
                if !(1..=Self::RIPOSO_MAX_MIN).contains(&m) {
                    return Err(format!("{nome} {m} fuori da 1-{}", Self::RIPOSO_MAX_MIN));
                }
            }
        }
        if let (Some(o), Some(sp)) = (self.oscura_dopo_min, self.spegni_dopo_min) {
            if sp <= o {
                return Err(format!(
                    "spegni_dopo_min ({sp}) deve venire dopo oscura_dopo_min ({o})"
                ));
            }
        }
        if let Some(b) = self.beep {
            if !Self::BEEP_HZ.contains(&b.frequenza_hz) {
                return Err(format!(
                    "beep: frequenza {} Hz fuori da {}-{}",
                    b.frequenza_hz,
                    Self::BEEP_HZ.start(),
                    Self::BEEP_HZ.end()
                ));
            }
            if !Self::BEEP_MS.contains(&b.durata_ms) {
                return Err(format!(
                    "beep: durata {} ms fuori da {}-{}",
                    b.durata_ms,
                    Self::BEEP_MS.start(),
                    Self::BEEP_MS.end()
                ));
            }
            if !(1..=100).contains(&b.volume) {
                return Err(format!("beep: volume {} fuori da 1-100", b.volume));
            }
        }
        Ok(())
    }

    /// I fotogrammi al secondo da usare: il valore del progetto, riportato
    /// fra [`Self::FPS_MIN`] e [`Self::FPS_MAX`], o il predefinito.
    pub fn fps_effettivi(pannello: Option<&PannelloConfig>) -> u32 {
        pannello
            .and_then(|p| p.fps)
            .map(|f| f.clamp(Self::FPS_MIN, Self::FPS_MAX))
            .unwrap_or(Self::FPS_PREDEFINITI)
    }
}

/// Tabella lingue di progetto: messaggi nativi + traduzioni, indicizzati per
/// token/chiave. Il viewer risolve i riferimenti `{{token}}` nei campi testo
/// degli oggetti secondo la lingua corrente.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LanguageTable {
    /// Codice della lingua sorgente/predefinita (es. "it"). Vuoto se non impostata.
    #[serde(default)]
    pub default: String,
    /// Codici lingua presenti nella tabella, in ordine (es. ["it","en","de"]).
    #[serde(default)]
    pub langs: Vec<String>,
    /// Voci messaggio, una per token.
    #[serde(default)]
    pub entries: Vec<LangEntry>,
}

/// Una voce della tabella lingue: un token e le sue traduzioni per codice lingua.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LangEntry {
    /// Token/chiave usato negli oggetti come `{{key}}`.
    pub key: String,
    /// codice lingua → testo tradotto.
    #[serde(default)]
    pub values: std::collections::BTreeMap<String, String>,
    /// Le lingue di questa voce che sono state riempite **dalla macchina**.
    ///
    /// Serve a non sovrascrivere il lavoro umano: una traduzione corretta a
    /// mano esce da questo elenco e la passata automatica successiva la salta
    /// (Q43, punto 4). Senza il segno, l'unico modo per proteggere una
    /// correzione sarebbe ricordarsi di non ripremere il pulsante — e chi
    /// l'aveva corretta se ne accorgerebbe col pannello già in campo.
    ///
    /// Assente in un progetto scritto a mano = tutto umano, che è il verso
    /// prudente.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auto: Vec<String>,
    /// Traduzioni **proposte** dalla macchina e non ancora approvate: lingua →
    /// testo.
    ///
    /// Stanno qui e non in `values` di proposito: una proposta non deve poter
    /// raggiungere un pannello. Ci finisce ciò che è tornato **mutilato** —
    /// tipicamente un segnaposto di formato perso per strada (`{value:.1f}`),
    /// che su un widget significa mostrare la frase senza il proprio numero.
    ///
    /// Prima del 16-09-2026 quelle righe venivano semplicemente **scartate**, e
    /// all'autore restava un avviso criptico e nessun modo di recuperare il
    /// lavoro. Ora la proposta si vede, in rosso, e si corregge e approva a
    /// mano: è la richiesta del maintainer, ed è anche l'unica forma in cui una
    /// traduzione incerta è utile invece che pericolosa.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub proposte: std::collections::BTreeMap<String, String>,
}

/// Sostituisce le occorrenze `{{token}}` in `s` con la traduzione per `lang`.
///
/// Fino al 15-09-2026 la risoluzione viveva **solo nei due viewer** — il
/// browser e il pannello LVGL — perché si dava per scontato che i token
/// finissero sempre su uno schermo. Non è vero: una notifica Telegram o una
/// email partono senza schermo, e ci arrivavano dentro i token grezzi.
///
/// I casi sono in `tests/fixtures/risoluzione-token.json`, alla radice del
/// repo, e li leggono **tutti e tre** i risolutori (qui, `projectI18n.ts`,
/// `lvgl_render.rs`). Tre porte dello stesso comportamento sono tre modi di
/// divergere: quando erano due, divergevano davvero in due punti.
pub fn resolve_msg(s: &str, lang: &str, table: &LanguageTable) -> String {
    if s.is_empty() || !s.contains("{{") {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        rest = &rest[open + 2..];
        let Some(close) = rest.find("}}") else {
            out.push_str("{{");
            out.push_str(rest);
            return out;
        };
        let key = rest[..close].trim();
        // Una chiave non contiene spazi — stessa regola dell'espressione
        // regolare del web, senza la quale `{{a b}}` sarebbe prosa da una parte
        // e un token dall'altra.
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            out.push_str("{{");
            out.push_str(&rest[..close]);
            out.push_str("}}");
        } else {
            let tradotto = table
                .entries
                .iter()
                .find(|e| e.key == key)
                .and_then(|e| e.values.get(lang).or_else(|| e.values.get(&table.default)))
                .cloned()
                .unwrap_or_else(|| format!("{{{{{key}}}}}"));
            out.push_str(&tradotto);
        }
        rest = &rest[close + 2..];
    }
    out.push_str(rest);
    out
}

/// Version of this runtime, stamped into `project.yaml` on every save and the
/// one place every other reader asks (update checks, `/api/system`, MCP, the
/// control panel, the LVGL viewer).
///
/// Since 22-11-2026 it comes from **outside the binary**: `HMI_VERSION`, set by
/// the image (`ENV` in the Containerfiles), by the Tiny TY launch scripts (the
/// package's `VERSIONE` file) and by the native start scripts (the repo's
/// `VERSION` file). `Cargo.toml` carries only the release number, so a new
/// `-dev.N` or `-rc.N` no longer recompiles every `sws-*` crate (cargo hashes
/// the package version into each crate's identity). Without `HMI_VERSION` — a
/// bare `cargo run` — the release number from `Cargo.toml` is the fallback.
/// Plan: `docs/plans/2026-11-22-dev-rc-release-e-portale-di-sviluppo.md`.
pub fn runtime_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| version_from(std::env::var("HMI_VERSION").ok()))
}

/// `HMI_VERSION` if it is a version, else the crate's. A malformed value (a
/// typo in a quadlet, `2.27.0 (abc123)` pasted whole) must not end up in
/// update comparisons: only its first word counts, and it must start with a
/// digit and contain two dots.
fn version_from(env: Option<String>) -> String {
    env.as_deref()
        .and_then(|v| v.split_whitespace().next())
        .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()) && v.split('.').count() >= 3)
        .map(str::to_string)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

#[cfg(test)]
mod version_tests {
    use super::version_from;

    #[test]
    fn the_version_comes_from_outside_when_given() {
        assert_eq!(version_from(Some("2.27.0-dev.3".into())), "2.27.0-dev.3");
        assert_eq!(version_from(Some("2.26.0-rc.27".into())), "2.26.0-rc.27");
        // The Tiny TY package's file says `2.26.0-rc.25 (abc1234)`.
        assert_eq!(
            version_from(Some("2.26.0-rc.25 (abc1234)".into())),
            "2.26.0-rc.25"
        );
    }

    #[test]
    fn without_a_usable_value_the_crate_version_holds() {
        let own = env!("CARGO_PKG_VERSION");
        assert_eq!(version_from(None), own);
        assert_eq!(version_from(Some(String::new())), own);
        assert_eq!(version_from(Some("  ".into())), own);
        assert_eq!(version_from(Some("dev".into())), own);
        assert_eq!(version_from(Some("2.27".into())), own);
    }
}

impl Project {
    /// Parse `<project_dir>/project.yaml`, applicando `secrets.yaml` sopra se
    /// c'è (Passo 2, `hmi-core::segreti`). È il punto unico di lettura: ogni
    /// chiamante (IA, browse, plugin, `soft_reload_project`, `open_project`…)
    /// vede i sette campi-segreto già in chiaro, senza dover sapere che da
    /// oggi vivono in un file diverso.
    pub fn load(project_dir: &Path) -> anyhow::Result<Self> {
        crate::segreti::carica_progetto(project_dir)
    }

    /// Il vecchio `load`: solo `project.yaml`, senza `secrets.yaml`. Usato da
    /// [`crate::segreti::carica_progetto`] per non ricorrere su sé stesso —
    /// nessun altro chiamante dovrebbe usarlo: vedrebbe i sette campi vuoti
    /// in un progetto migrato.
    pub(crate) fn load_senza_segreti(project_dir: &Path) -> anyhow::Result<Self> {
        let path = project_dir.join("project.yaml");
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        serde_yaml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    /// True when this project was last saved by a different runtime version
    /// (or by one too old to record it). The IDE uses this to surface an
    /// "update project" prompt.
    pub fn needs_update(&self) -> bool {
        self.saved_by.as_deref() != Some(runtime_version())
    }

    /// Stamp the current runtime version into `saved_by` and serialize to YAML.
    /// All `project.yaml` writers go through this so the on-disk stamp always
    /// reflects the runtime that produced the file.
    pub fn stamp_and_serialize(&mut self) -> Result<String, serde_yaml::Error> {
        self.saved_by = Some(runtime_version().to_string());
        serde_yaml::to_string(self)
    }

    /// Stamp the runtime version and write `<project_dir>/project.yaml`.
    pub fn save_to(&mut self, project_dir: &Path) -> anyhow::Result<()> {
        let yaml = self.stamp_and_serialize()?;
        let path = project_dir.join("project.yaml");
        std::fs::write(&path, yaml).with_context(|| format!("writing {}", path.display()))
    }

    /// Register every tag from the definition list in `db` with an initial
    /// value matching its declared `data_type`, quality `Uncertain`, never
    /// received (`TagDb::semina`). Plugins overwrite it with a real reading.
    pub async fn populate_tags(&self, db: &TagDb) {
        for tag in &self.tags {
            db.semina(tag.id.clone(), tag.initial_value()).await;
        }
    }
}

#[cfg(test)]
mod template_tests {
    use super::*;

    /// Ogni template deve caricarsi **col parser vero**.
    ///
    /// È il controllo che nessuno faceva, e costava caro: `enip-demo` e
    /// `sparkplug-demo` erano privi di `meta.version`, quindi creare un
    /// progetto da loro produceva qualcosa che il runtime **rifiutava di
    /// aprire** con `project parse error`. Erano rotti da quando sono stati
    /// scritti, e l'unico modo di scoprirlo era provarli a mano.
    ///
    /// Un controllo scritto in Python o in shell approssimerebbe le regole del
    /// parser e prima o poi divergerebbe; qui si usa `Project::load`, cioè
    /// esattamente ciò che il runtime esegue all'apertura. Non può disallinearsi
    /// perché non è una copia.
    #[test]
    fn tutti_i_template_si_caricano() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/templates");
        let mut visti = 0;
        let mut rotti = Vec::new();
        for e in std::fs::read_dir(&dir).expect("examples/templates deve esistere") {
            let p = e.expect("voce leggibile").path();
            if !p.is_dir() || !p.join("project.yaml").exists() {
                continue;
            }
            visti += 1;
            let nome = p.file_name().unwrap().to_string_lossy().to_string();
            if let Err(err) = Project::load(&p) {
                rotti.push(format!("{nome}: {err:#}"));
            }
        }
        assert!(
            visti >= 10,
            "trovati solo {visti} template: il percorso è sbagliato, non è che ne esistano pochi"
        );
        assert!(
            rotti.is_empty(),
            "{} template non si caricano — creare un progetto da questi dà \
             `project parse error` e il progetto non si apre:\n  {}",
            rotti.len(),
            rotti.join("\n  ")
        );
    }

    /// The project symbols of the templates pass the rules of the compiler
    /// (29-11-2026, the value display of the demo twins): loading a project
    /// does not compile its symbols, and a symbol that the rules refuse shows
    /// as a placeholder on the page.
    #[test]
    fn the_symbols_of_the_templates_compile() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/templates");
        let mut rotti = Vec::new();
        let mut values = 0;
        for e in std::fs::read_dir(&dir).expect("examples/templates deve esistere") {
            let p = e.expect("voce leggibile").path();
            let Ok(prj) = Project::load(&p) else { continue };
            for s in &prj.simboli {
                values += s
                    .ops
                    .iter()
                    .filter(|o| matches!(o, crate::simboli_prj::Op::Parte { kind, .. } if kind == "value"))
                    .count();
                if let Err(err) = crate::simboli_prj::compila_e_controlla(s) {
                    rotti.push(format!("{}/{}: {}", p.display(), s.slug, err.join("; ")));
                }
            }
        }
        assert!(rotti.is_empty(), "{}", rotti.join("\n"));
        // Two in the demo twins (the value display), two in sws-validator
        // (page v_p6: `value` of p6-value-display, `reading` of p6-photo-screen).
        assert_eq!(
            values, 4,
            "the value parts of the demo twins and of sws-validator"
        );
    }
}

/// Il risolutore dei token, sulla **stessa tabella di casi** che leggono il
/// test del web (`editor/tests/risoluzioneToken.test.ts`) e quello del
/// viewer LVGL (`lvgl_render.rs`). Tre porte dello stesso comportamento: se
/// divergono, lo stesso progetto dice tre cose diverse a seconda di chi lo
/// legge — e una di quelle tre è una notifica che arriva sul telefono di chi è
/// di turno.
#[cfg(test)]
mod last_device_tests {
    use super::*;

    #[test]
    fn an_old_project_has_no_device_and_writes_none() {
        let p: Project = serde_yaml::from_str("meta:\n  name: x\n  version: '1'\n").unwrap();
        assert!(p.last_device.is_none());
        assert!(!serde_yaml::to_string(&p).unwrap().contains("last_device"));
    }

    #[test]
    fn the_device_round_trips_without_a_password() {
        let mut p: Project = serde_yaml::from_str("meta:\n  name: x\n  version: '1'\n").unwrap();
        p.last_device = Some(LastDevice {
            url: "https://wp630.local:7444".into(),
            username: "admin".into(),
        });
        let y = serde_yaml::to_string(&p).unwrap();
        assert!(y.contains("last_device"));
        assert!(!y.contains("password"));
        let back: Project = serde_yaml::from_str(&y).unwrap();
        assert_eq!(back.last_device, p.last_device);
        // No user: the key is left out.
        p.last_device = Some(LastDevice {
            url: "http://10.0.0.5:7444".into(),
            username: String::new(),
        });
        assert!(!serde_yaml::to_string(&p).unwrap().contains("username"));
    }

    #[test]
    fn only_http_addresses_are_valid() {
        let d = |u: &str| LastDevice {
            url: u.into(),
            username: String::new(),
        };
        assert!(d("https://wp630.local:7444").validate().is_ok());
        assert!(d("http://10.0.1.204:7444").validate().is_ok());
        assert!(d("ftp://x").validate().is_err());
        assert!(d("javascript:alert(1)").validate().is_err());
        assert!(d("http://a b").validate().is_err());
        assert!(d(&format!("http://{}", "a".repeat(600)))
            .validate()
            .is_err());
    }
}

#[cfg(test)]
mod sorgenti_da_rivedere_tests {
    use super::*;

    /// Q58 — un progetto che viene da un template non deve collegarsi a
    /// indirizzi che nessuno ha guardato. Il flag è per progetto (non per
    /// sorgente) e deve essere invisibile a chi non ce l'ha.
    #[test]
    fn un_progetto_che_non_lo_dichiara_parte_come_prima() {
        // È la garanzia di retrocompatibilità: tutti i progetti già in giro
        // non hanno questo campo, e devono continuare ad avviare le sorgenti.
        let p: Project = serde_yaml::from_str("meta:\n  name: x\n  version: '1'\n").unwrap();
        assert!(!p.sorgenti_da_rivedere);
    }

    #[test]
    fn acceso_si_rilegge_acceso() {
        let p: Project =
            serde_yaml::from_str("meta:\n  name: x\n  version: '1'\nsorgenti_da_rivedere: true\n")
                .unwrap();
        assert!(p.sorgenti_da_rivedere);
    }

    #[test]
    fn spento_non_si_scrive_affatto() {
        // Il campo comparirebbe in ogni project.yaml del parco, e un campo che
        // c'è sempre e vale sempre `false` è rumore che poi nessuno legge.
        let p: Project = serde_yaml::from_str("meta:\n  name: x\n  version: '1'\n").unwrap();
        let fuori = serde_yaml::to_string(&p).unwrap();
        assert!(!fuori.contains("sorgenti_da_rivedere"), "{fuori}");
    }

    #[test]
    fn acceso_sopravvive_al_giro_completo() {
        let mut p: Project = serde_yaml::from_str("meta:\n  name: x\n  version: '1'\n").unwrap();
        p.sorgenti_da_rivedere = true;
        let fuori = serde_yaml::to_string(&p).unwrap();
        let ri: Project = serde_yaml::from_str(&fuori).unwrap();
        assert!(
            ri.sorgenti_da_rivedere,
            "perso nel salva-e-rileggi:\n{fuori}"
        );
    }
}

#[cfg(test)]
mod impostazione_iniziale_tests {
    use super::*;

    #[test]
    fn spenta_non_si_scrive_e_accesa_si_rilegge() {
        let mut p: Project = serde_yaml::from_str("meta:\n  name: x\n  version: '1'\n").unwrap();
        assert!(!p.impostazione_iniziale);
        assert!(!serde_yaml::to_string(&p)
            .unwrap()
            .contains("impostazione_iniziale"));
        p.impostazione_iniziale = true;
        let ri: Project = serde_yaml::from_str(&serde_yaml::to_string(&p).unwrap()).unwrap();
        assert!(ri.impostazione_iniziale);
    }

    /// `framebuffer_device` è uscito dal modello l'08-11-2026: un progetto che
    /// lo porta ancora si apre, e al primo salvataggio il campo sparisce.
    #[test]
    fn il_framebuffer_device_di_prima_si_legge_e_si_perde() {
        let p: Project = serde_yaml::from_str(
            "meta:\n  name: x\n  version: '1'\ntarget:\n  kind: lvgl_framebuffer\n  framebuffer_device: /dev/fb0\n",
        )
        .unwrap();
        assert_eq!(
            p.target.as_ref().unwrap().kind,
            ProjectTargetKind::LvglFramebuffer
        );
        assert!(!serde_yaml::to_string(&p)
            .unwrap()
            .contains("framebuffer_device"));
    }
}

#[cfg(test)]
mod risoluzione_token_tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Caso {
        nome: String,
        testo: String,
        lang: String,
        atteso: String,
    }

    #[derive(serde::Deserialize)]
    struct Fixture {
        tabella: LanguageTable,
        casi: Vec<Caso>,
    }

    #[test]
    fn la_tabella_di_casi_condivisa_con_web_e_lvgl() {
        let percorso = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/risoluzione-token.json"
        );
        let testo = std::fs::read_to_string(percorso)
            .unwrap_or_else(|e| panic!("la tabella di casi condivisa manca ({percorso}): {e}"));
        let f: Fixture = serde_json::from_str(&testo).expect("tabella di casi non valida");
        assert!(!f.casi.is_empty(), "la tabella di casi è vuota");
        let mut rotti = Vec::new();
        for c in &f.casi {
            let avuto = resolve_msg(&c.testo, &c.lang, &f.tabella);
            if avuto != c.atteso {
                rotti.push(format!(
                    "  «{}»\n    testo   {:?}\n    atteso  {:?}\n    avuto   {:?}",
                    c.nome, c.testo, c.atteso, avuto
                ));
            }
        }
        assert!(
            rotti.is_empty(),
            "{} caso/i divergono dagli altri due motori:\n{}",
            rotti.len(),
            rotti.join("\n")
        );
    }
}

impl SourceDef {
    /// Whether the source is to be started (`enabled`, 21-11-2026).
    pub fn enabled(&self) -> bool {
        match self {
            SourceDef::ModbusTcp(c) => c.enabled,
            SourceDef::ModbusRtu(c) => c.enabled,
            SourceDef::OpcUaServer(c) => c.enabled,
            SourceDef::Mqtt(c) => c.enabled,
            SourceDef::OpcUaClient(c) => c.enabled,
            SourceDef::HomeAssistant(c) => c.enabled,
            SourceDef::S7(c) => c.enabled,
            SourceDef::EnIp(c) => c.enabled,
            SourceDef::Host(c) => c.enabled,
            SourceDef::Plx800Io(c) => c.enabled,
            SourceDef::LogicLab(c) => c.enabled,
            SourceDef::HttpProbe(c) => c.enabled,
            SourceDef::SshExec(c) => c.enabled,
        }
    }

    /// The expected absence of the source (17-12-2026). Only Modbus TCP and
    /// Modbus RTU have the field today, where the case exists (the inverter
    /// at night, the modules of a bench). The supervisor reads it only from
    /// here: another protocol adds a field and a line in this `match`.
    pub fn expected_absence(&self) -> Option<&ExpectedAbsence> {
        match self {
            SourceDef::ModbusTcp(c) => c.expected_absence.as_ref(),
            SourceDef::ModbusRtu(c) => c.expected_absence.as_ref(),
            SourceDef::OpcUaServer(_)
            | SourceDef::Mqtt(_)
            | SourceDef::OpcUaClient(_)
            | SourceDef::HomeAssistant(_)
            | SourceDef::S7(_)
            | SourceDef::EnIp(_)
            | SourceDef::Host(_)
            | SourceDef::Plx800Io(_)
            | SourceDef::LogicLab(_)
            | SourceDef::HttpProbe(_)
            | SourceDef::SshExec(_) => None,
        }
    }

    /// La stessa sorgente, ma **incapace di scrivere**: ogni mappatura di
    /// write-back viene tolta.
    ///
    /// Serve alle istanze IDE. Fino al 16-09-2026 l'IDE apriva il progetto e
    /// avviava le sorgenti come un runtime d'impianto, writer compresi: un
    /// portatile nella LAN giusta poteva **comandare ferro vero** — nel caso
    /// reale che l'ha fatto scoprire, quattro tapparelle Shelly — senza che
    /// nessuno l'avesse chiesto e senza che niente lo dicesse. Che non
    /// succedesse era merito del broker irraggiungibile, non del codice.
    ///
    /// Si toglie **qui e non nei plugin**: i plugin sono otto e ognuno ha la
    /// propria forma di scrittura (`publish_topic`, `writable`,
    /// `write_domain`…). Otto punti sono otto occasioni di dimenticarne uno il
    /// giorno che se ne aggiunge un nono.
    pub fn sola_lettura(mut self) -> Self {
        match &mut self {
            SourceDef::Mqtt(c) => {
                for t in &mut c.topics {
                    t.publish_topic = None;
                }
                if let Some(spb) = &mut c.sparkplug {
                    for m in &mut spb.metrics {
                        m.writable = false;
                    }
                }
            }
            SourceDef::HomeAssistant(c) => {
                for e in &mut c.entities {
                    e.write_domain = None;
                    e.write_service = None;
                }
            }
            SourceDef::S7(c) => {
                for t in &mut c.tags {
                    t.writable = false;
                }
            }
            SourceDef::EnIp(c) => {
                for t in &mut c.tags {
                    t.writable = false;
                }
            }
            // Host: sola lettura per costruzione, non ha campi di scrittura.
            SourceDef::Host(_) => {}
            // PLX800: one switch for the whole source; without it the source
            // does not even take the writer lock.
            SourceDef::Plx800Io(c) => c.writes = false,
            SourceDef::LogicLab(c) => c.writes = false,
            // HTTP probe: read only by construction, like Host.
            SourceDef::HttpProbe(_) => {}
            // SSH: the command is the only action of the source. Without it
            // the source does not take its command tag.
            SourceDef::SshExec(c) => c.command.clear(),
            // Modbus e OPC-UA: la scrittura non passa da un campo della
            // sorgente ma dal registro/nodo mappato, e il divieto vero sta a
            // valle in `write_tag`. Dichiarato qui perché un `_ => {}` muto
            // sembrerebbe una dimenticanza.
            SourceDef::ModbusTcp(_)
            | SourceDef::ModbusRtu(_)
            | SourceDef::OpcUaServer(_)
            | SourceDef::OpcUaClient(_) => {}
        }
        self
    }
}

#[cfg(test)]
mod tabella_eventi_tests {
    use super::*;

    /// La stessa tabella che l'editor considera predefinita: una fixture sola.
    #[test]
    fn i_default_sono_quelli_della_fixture_condivisa() {
        let f: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/tabella-eventi-predefinita.json"
        ))
        .unwrap();
        let attesa: TabellaEventi = serde_json::from_value(f["tabella"].clone()).unwrap();
        assert_eq!(TabellaEventi::default(), attesa);
        // Una riga assente prende il suo default, non «spento».
        let parziale: TabellaEventi =
            serde_json::from_str(r#"{"rientro":{"email":true,"telegram":false}}"#).unwrap();
        assert!(
            parziale.scatto.telegram
                && parziale.esito_aggiornamento.telegram
                && parziale.rientro.email
        );
    }
}

#[cfg(test)]
mod dispositivi_modbus_tests {
    use super::*;

    fn rtu(yaml: &str) -> ModbusRtuConfig {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn il_formato_di_prima_e_un_bus_con_un_dispositivo() {
        let c = rtu("id: l\ndevice: /dev/ttyS1\nunit_id: 4\nordine: cdab\nregisters: [{tag: a, address: 1}]\n");
        let d = c.dispositivi();
        assert_eq!(d.len(), 1);
        assert_eq!(
            (d[0].unit_id, d[0].ordine, d[0].timeout_ms),
            (4, OrdineModbus::Cdab, TIMEOUT_MODBUS_MS)
        );
        assert_eq!(d[0].registers[0].tag, "a");
    }

    #[test]
    fn con_devices_i_campi_di_prima_sono_ignorati() {
        let c = rtu(
            "id: l\ndevice: /dev/ttyS1\nregisters: [{tag: vecchio, address: 1}]\ndevices:\n  - {unit_id: 2, registers: [{tag: a, address: 0}]}\n  - {unit_id: 3, nome: inverter, modello: x/y@1, poll_interval_ms: 500, timeout_ms: 800, registers: []}\n",
        );
        let d = c.dispositivi();
        assert_eq!(d.iter().map(|x| x.unit_id).collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(d[1].poll_interval_ms, Some(500));
        assert_eq!(d[1].modello.as_deref(), Some("x/y@1"));
        assert!(d
            .iter()
            .all(|x| x.registers.iter().all(|r| r.tag != "vecchio")));
    }

    #[test]
    fn un_bus_vuoto_non_ha_dispositivi_e_il_formato_nuovo_non_scrive_i_campi_vecchi() {
        let c = rtu("id: l\ndevice: /dev/ttyS1\n");
        assert!(c.dispositivi().is_empty(), "registers ora è facoltativo");
        let c = rtu("id: l\ndevice: /dev/ttyS1\ndevices: [{unit_id: 2}]\n");
        let y = serde_yaml::to_string(&c).unwrap();
        assert!(!y.contains("registers: []"), "{y}");
        assert!(!y.contains("timeout_ms"), "predefinito omesso: {y}");
        assert_eq!(
            y.matches("unit_id").count(),
            1,
            "solo quello del dispositivo: {y}"
        );
    }
}

#[cfg(test)]
mod prove_disponibilita {
    use super::*;

    fn d(topic: &str, json_path: Option<&str>, vivo: &str) -> DisponibilitaMqtt {
        DisponibilitaMqtt {
            topic: topic.into(),
            json_path: json_path.map(Into::into),
            vivo: vivo.into(),
        }
    }

    #[test]
    fn zigbee2mqtt_in_json_e_in_chiaro() {
        let z = d("zigbee2mqtt/bridge/state", Some("state"), "online");
        assert!(z.e_vivo(br#"{"state":"online"}"#));
        // Il messaggio visto sul broker di casa il 28-10-2026.
        assert!(!z.e_vivo(br#"{"state":"offline"}"#));
        // Le versioni vecchie pubblicavano il testo nudo.
        assert!(z.e_vivo(b"online"));
        assert!(!z.e_vivo(b"offline"));
    }

    #[test]
    fn tasmota_shelly_esphome() {
        assert!(
            d("tele/x/LWT", None, "online").e_vivo(b"Online"),
            "maiuscole ignorate"
        );
        assert!(!d("tele/x/LWT", None, "online").e_vivo(b"Offline"));
        assert!(d("shelly/online", None, "true").e_vivo(b"true"));
        assert!(!d("shelly/online", None, "true").e_vivo(b"false"));
        assert!(
            d("esp/status", None, "online").e_vivo(b"\"online\""),
            "una stringa JSON si legge senza virgolette"
        );
    }

    #[test]
    fn un_campo_che_manca_non_e_vivo() {
        let z = d("t", Some("state"), "online");
        assert!(!z.e_vivo(br#"{"altro":"online"}"#));
        assert!(!z.e_vivo(b""));
    }

    #[test]
    fn il_nome_del_tag_si_compone_in_un_punto_solo() {
        assert_eq!(
            tag_disponibilita("mqtt-switch-garage"),
            "mqtt-switch-garage.disponibile"
        );
    }

    #[test]
    fn senza_disponibilita_il_yaml_resta_com_era() {
        let y = "id: m\nhost: h\ntopics: []\n";
        let c: MqttConfig = serde_yaml::from_str(y).unwrap();
        assert!(c.disponibilita.is_none());
        assert!(!serde_yaml::to_string(&c).unwrap().contains("disponibilita"));
        let con = "id: m\nhost: h\ntopics: []\ndisponibilita:\n  topic: zigbee2mqtt/bridge/state\n  json_path: state\n  vivo: online\n";
        let c: MqttConfig = serde_yaml::from_str(con).unwrap();
        assert_eq!(c.disponibilita.unwrap().vivo, "online");
    }

    #[test]
    fn il_tag_di_un_dispositivo_ha_un_segmento_solo() {
        assert_eq!(
            tag_disponibilita_dispositivo("mqtt-casa", "presa.sandokan"),
            "mqtt-casa.presa_sandokan.disponibile"
        );
        assert_eq!(
            tag_disponibilita_dispositivo("mqtt-casa", "Tapparella.PianoTerra.Bagno"),
            "mqtt-casa.tapparella_pianoterra_bagno.disponibile"
        );
    }

    #[test]
    fn i_dispositivi_e_la_riga_che_li_nomina() {
        let senza = "id: m\nhost: h\ntopics:\n- tag: a\n  topic: t\n";
        let c: MqttConfig = serde_yaml::from_str(senza).unwrap();
        let y = serde_yaml::to_string(&c).unwrap();
        assert!(!y.contains("dispositiv"), "{y}");
        let con = "id: m\nhost: h\ntopics:\n- tag: a\n  topic: zigbee2mqtt/presa\n  dispositivo: presa\ndispositivi:\n- id: presa\n  disponibilita:\n    topic: zigbee2mqtt/presa/availability\n    json_path: state\n    vivo: online\n";
        let c: MqttConfig = serde_yaml::from_str(con).unwrap();
        assert_eq!(c.dispositivi.len(), 1);
        assert_eq!(c.topics[0].dispositivo.as_deref(), Some("presa"));
        let di_nuovo: MqttConfig =
            serde_yaml::from_str(&serde_yaml::to_string(&c).unwrap()).unwrap();
        assert_eq!(di_nuovo.dispositivi, c.dispositivi);
    }
}

#[cfg(test)]
mod tests_regole_ia {
    use super::*;

    #[test]
    fn ogni_scopo_riceve_impianto_generali_e_le_sue() {
        let r: RegoleIa = serde_yaml::from_str(
            "impianto: Fotovoltaico in montagna\nregole:\n  generali: Unità SI.\n  traduzione: marcia = run\n",
        )
        .unwrap();
        let t = r.per_scopo("traduzione").unwrap();
        assert!(
            t.contains("Impianto: Fotovoltaico")
                && t.contains("Unità SI.")
                && t.contains("marcia = run")
        );
        let a = r.per_scopo("assistente").unwrap();
        assert!(
            !a.contains("marcia = run"),
            "le regole di uno scopo non vanno agli altri"
        );
        assert_eq!(RegoleIa::default().per_scopo("assistente"), None);
    }

    #[test]
    fn un_campo_troppo_lungo_si_vede_e_uno_sconosciuto_non_passa() {
        let mut r = RegoleIa::default();
        r.regole.simboli = Some("x".repeat(REGOLE_IA_MAX + 1));
        assert_eq!(r.troppo_lunghi(), vec![("simboli", REGOLE_IA_MAX + 1)]);
        assert!(serde_yaml::from_str::<RegoleIa>("regole:\n  chiave: segreta\n").is_err());
    }

    #[test]
    fn un_progetto_senza_regole_non_scrive_la_voce() {
        let r = RegoleIa {
            impianto: Some("Casa".into()),
            ..Default::default()
        };
        let y = serde_yaml::to_string(&r).unwrap();
        assert!(!y.contains("regole"), "{y}");
    }
}

#[cfg(test)]
mod tests_pannello {
    use super::PannelloConfig;

    #[test]
    fn fps_predefiniti_e_limiti() {
        assert_eq!(PannelloConfig::fps_effettivi(None), 20);
        let p = |f| PannelloConfig {
            fps: Some(f),
            ..Default::default()
        };
        assert_eq!(PannelloConfig::fps_effettivi(Some(&p(10))), 10);
        assert_eq!(PannelloConfig::fps_effettivi(Some(&p(0))), 1);
        assert_eq!(PannelloConfig::fps_effettivi(Some(&p(240))), 60);
        assert_eq!(
            PannelloConfig::fps_effettivi(Some(&PannelloConfig::default())),
            20
        );
    }

    #[test]
    fn valida_i_limiti() {
        use super::BeepTocco;
        assert!(PannelloConfig::default().valida().is_ok());
        let ok = PannelloConfig {
            fps: Some(20),
            luminosita: Some(80),
            dimmed_brightness: Some(20),
            oscura_dopo_min: Some(5),
            spegni_dopo_min: Some(30),
            beep: Some(BeepTocco::default()),
        };
        assert!(ok.valida().is_ok());
        let con = |f: fn(&mut PannelloConfig)| {
            let mut p = ok.clone();
            f(&mut p);
            p.valida()
        };
        assert!(con(|p| p.fps = Some(0)).is_err());
        assert!(con(|p| p.luminosita = Some(2)).is_err());
        assert!(con(|p| p.luminosita = Some(101)).is_err());
        assert!(con(|p| p.oscura_dopo_min = Some(0)).is_err());
        assert!(con(|p| p.dimmed_brightness = Some(0)).is_err());
        assert!(
            con(|p| p.dimmed_brightness = Some(80)).is_err(),
            "not below the normal light"
        );
        assert!(con(|p| p.dimmed_brightness = None).is_ok());
        // Spegnere prima di oscurare non ha senso: si dice.
        let e = con(|p| p.spegni_dopo_min = Some(5)).unwrap_err();
        assert!(e.contains("dopo oscura_dopo_min"), "{e}");
        // Solo spegnimento, senza oscuramento: lecito.
        assert!(con(|p| p.oscura_dopo_min = None).is_ok());
        assert!(con(|p| p.beep = Some(BeepTocco {
            frequenza_hz: 50,
            ..BeepTocco::default()
        }))
        .is_err());
        assert!(con(|p| p.beep = Some(BeepTocco {
            durata_ms: 0,
            ..BeepTocco::default()
        }))
        .is_err());
        assert!(con(|p| p.beep = Some(BeepTocco {
            volume: 0,
            ..BeepTocco::default()
        }))
        .is_err());
    }

    #[test]
    fn un_progetto_senza_luce_resta_come_prima() {
        // I progetti del 12-11 hanno solo `fps`: si leggono, e riscritti non
        // guadagnano campi.
        let p: PannelloConfig = serde_yaml::from_str("fps: 15\n").unwrap();
        assert_eq!(p.fps, Some(15));
        assert_eq!(p.luminosita, None);
        assert_eq!(serde_yaml::to_string(&p).unwrap().trim(), "fps: 15");
    }
}

#[cfg(test)]
mod portrait_tests {
    use super::{is_portrait, Orientation};

    /// A copy made with «Change resolution» has 600×1024 and no
    /// `orientation` (collaudo 2.27.0, 27-11-2026): it is portrait.
    #[test]
    fn a_page_higher_than_wide_is_portrait_without_the_field() {
        assert!(is_portrait(None, Some(600.0), Some(1024.0)));
        assert!(!is_portrait(None, Some(1024.0), Some(600.0)));
        assert!(!is_portrait(None, None, Some(1024.0)));
        assert!(!is_portrait(None, Some(0.0), Some(1024.0)));
        assert!(!is_portrait(None, Some(800.0), Some(800.0)));
        // The field, when there, decides.
        assert!(is_portrait(
            Some(Orientation::Portrait),
            Some(1024.0),
            Some(600.0)
        ));
        assert!(!is_portrait(
            Some(Orientation::Landscape),
            Some(600.0),
            Some(1024.0)
        ));
    }
}

// ── Energy (05-12-2026, plan docs/plans/2026-11-01-gestione-energia.md) ──────

/// The energy section of a project: who brings energy (grid, production,
/// storage) and who uses it (the consumers, in a tree). The runtime turns the
/// tags into kWh per minute; the consumption of the house comes from the roles,
/// or from `house_power_tag`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnergyConfig {
    /// The connection to the grid: power + = import, − = export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<EnergyMeter>,
    /// Who produces (photovoltaic): power + = produced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub production: Vec<EnergyMeter>,
    /// Who stores (a battery): power + = charge, − = discharge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub storage: Vec<EnergyMeter>,
    /// A tag with the power the house uses, when a device measures it (the load
    /// of an inverter). Absent: import − export + production − charge + discharge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub house_power_tag: Option<String>,
    /// The consumers, as a tree: a node with no tag is a group of its children.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consumers: Vec<EnergyNode>,
    /// How many days the minutes are kept; then they become hours, kept for
    /// ever (the sums do not change). Absent: 365.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute_days: Option<u32>,
    /// Past this time with no value, a power is no longer integrated: the hole
    /// is counted as not covered, not invented. Absent: 900 s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gap_s: Option<u32>,
}

/// A meter of the grid, of a production or of a storage. The counters are
/// cumulative energies (kWh or Wh) and win over the power when present.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnergyMeter {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The power (W or kW): its sign gives the direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_tag: Option<String>,
    /// The energy in: import from the grid, production, charge of a storage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_in: Option<String>,
    /// The energy out: export to the grid, discharge of a storage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_out: Option<String>,
}

/// A consumer, or a group of consumers. With a tag, the node measures itself;
/// with children too, «not attributed» is the node minus its children.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EnergyNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_tag: Option<String>,
    /// A cumulative energy (kWh or Wh): wins over the power when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<EnergyNode>,
}

impl EnergyConfig {
    /// The days the minutes are kept.
    pub fn minute_days(&self) -> u32 {
        self.minute_days.unwrap_or(365).max(1)
    }
    /// The longest gap of a power that is still integrated, in seconds.
    pub fn max_gap_s(&self) -> u32 {
        self.max_gap_s.unwrap_or(900).max(10)
    }
    /// Every consumer node, depth first, with its parent id.
    pub fn consumer_nodes(&self) -> Vec<(&EnergyNode, Option<&str>)> {
        fn walk<'a>(
            n: &'a EnergyNode,
            parent: Option<&'a str>,
            out: &mut Vec<(&'a EnergyNode, Option<&'a str>)>,
        ) {
            out.push((n, parent));
            for c in &n.children {
                walk(c, Some(&n.id), out);
            }
        }
        let mut out = Vec::new();
        for n in &self.consumers {
            walk(n, None, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod report_section_tests {
    use super::{ReportDef, ReportMeasure, ReportSection};

    /// A report of before 15-12-2026 has no `sections`: it writes the three
    /// tables of before, and it is saved back without the new keys.
    #[test]
    fn a_report_without_sections_is_the_report_of_before() {
        let yaml = "id: r1\ntags:\n- a\n- b\nintervallo_min: 30\n";
        let r: ReportDef = serde_yaml::from_str(yaml).unwrap();
        let s = r.effective_sections();
        assert!(matches!(&s[0], ReportSection::Statistics { tags, .. } if tags == &["a", "b"]));
        assert!(matches!(
            &s[1],
            ReportSection::Table {
                interval_min: Some(30),
                ..
            }
        ));
        assert!(matches!(&s[2], ReportSection::Alarms { .. }));
        assert_eq!(r.all_tags(), ["a", "b"]);
        let back = serde_yaml::to_string(&r).unwrap();
        assert!(
            !back.contains("sections") && !back.contains("look"),
            "{back}"
        );
        // `allarmi: false` takes the alarms away.
        let r: ReportDef = serde_yaml::from_str("id: r1\ntags: [a]\nallarmi: false\n").unwrap();
        assert_eq!(r.effective_sections().len(), 2);
    }

    /// The example of the plan: with `sections`, `tags` and `allarmi` do not
    /// count, and the tags come from the sections, without repeats.
    #[test]
    fn the_sections_of_the_plan_are_read_and_written() {
        let yaml = r##"
id: report_1
tags: [ignored]
look: { logo: assets/logo.png, accent_color: "#2563eb", orientation: portrait }
sections:
- type: summary
  title: Consumi
  rows:
  - { tag: casa.pdc.kwh, measure: consumption }
  - { tag: casa.sala.temp, measure: time_above, threshold: 24 }
- { type: chart, kind: bars, tags: [casa.fv.potenza, casa.pdc.kwh], interval_min: 60 }
- { type: table, tags: [casa.sala.temp] }
- { type: energy }
- { type: text, text: Note }
"##;
        let r: ReportDef = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(r.sections.len(), 5);
        assert_eq!(
            r.all_tags(),
            ["casa.pdc.kwh", "casa.sala.temp", "casa.fv.potenza"]
        );
        let ReportSection::Summary { rows, .. } = &r.sections[0] else {
            panic!("a summary")
        };
        assert_eq!(rows[1].measure, ReportMeasure::TimeAbove);
        assert!(rows[1].measure.needs_threshold() && !rows[0].measure.needs_threshold());
        // No alarms section: `allarmi` (true by default) adds none.
        assert!(!r
            .effective_sections()
            .iter()
            .any(|s| matches!(s, ReportSection::Alarms { .. })));
        let again: ReportDef = serde_yaml::from_str(&serde_yaml::to_string(&r).unwrap()).unwrap();
        assert_eq!(again, r);
    }
}

#[cfg(test)]
mod expected_absence_tests {
    use super::*;

    const TCP: &str =
        "kind: modbus_tcp\nid: inv\nhost: 10.0.1.20\nport: 502\npoll_interval_ms: 1000\n";
    const RTU: &str = "kind: modbus_rtu\nid: line\ndevice: /dev/ttyS1\nbaud_rate: 9600\nparity: N\ndata_bits: 8\nstop_bits: 1\npoll_interval_ms: 1000\n";

    fn source(yaml: &str) -> SourceDef {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn a_source_without_the_field_is_written_as_before() {
        for yaml in [TCP, RTU] {
            let s = source(yaml);
            assert!(s.expected_absence().is_none());
            let out = serde_yaml::to_string(&s).unwrap();
            assert!(!out.contains("expected_absence"), "{out}");
            // Read again: the same source, still without the field.
            let again = source(&out);
            assert_eq!(serde_yaml::to_string(&again).unwrap(), out);
        }
    }

    #[test]
    fn the_field_is_read_and_written_on_tcp_and_rtu() {
        let tcp = format!("{TCP}expected_absence:\n  tag: bench.modules_expected\n  when: false\n");
        let rtu = format!("{RTU}expected_absence:\n  from: '17:00'\n  to: '07:30'\n");
        for yaml in [tcp, rtu] {
            let s = source(&yaml);
            let a = s.expected_absence().expect("the field is read").clone();
            let out = serde_yaml::to_string(&s).unwrap();
            let again = source(&out);
            assert_eq!(again.expected_absence(), Some(&a), "{out}");
        }
        let s = source(&format!(
            "{TCP}expected_absence:\n  tag: bench.modules_expected\n  when: false\n"
        ));
        let a = s.expected_absence().unwrap();
        assert_eq!(a.condition_tag(), Some("bench.modules_expected"));
        assert!(!a.when);
        assert_eq!((a.from.as_deref(), a.to.as_deref()), (None, None));
    }

    #[test]
    fn defaults_when_true_and_skips_empty_fields() {
        let a: ExpectedAbsence = serde_yaml::from_str("tag: night\n").unwrap();
        assert!(a.when);
        assert_eq!(serde_yaml::to_string(&a).unwrap(), "tag: night\n");
        let empty: ExpectedAbsence = serde_yaml::from_str("{}").unwrap();
        assert_eq!(serde_yaml::to_string(&empty).unwrap(), "{}\n");
    }

    #[test]
    fn other_kinds_have_no_expected_absence() {
        let mqtt = source("kind: mqtt\nid: m\nhost: h\ntopics: []\n");
        assert!(mqtt.expected_absence().is_none());
    }

    #[test]
    fn the_tag_holds_only_with_its_good_value() {
        let a: ExpectedAbsence = serde_yaml::from_str("tag: night\n").unwrap();
        assert!(a.holds(Some(true), 720));
        assert!(!a.holds(Some(false), 720));
        // Missing, not Good or not a bool: not at rest.
        assert!(!a.holds(None, 720));
        let inverse: ExpectedAbsence =
            serde_yaml::from_str("tag: expected\nwhen: false\n").unwrap();
        assert!(inverse.holds(Some(false), 720));
        assert!(!inverse.holds(Some(true), 720));
        assert!(!inverse.holds(None, 720));
        // An empty tag is no condition, even with a value.
        let blank: ExpectedAbsence = serde_yaml::from_str("tag: ' '\n").unwrap();
        assert!(!blank.holds(Some(true), 720));
    }

    #[test]
    fn the_window_holds_across_midnight() {
        let a: ExpectedAbsence = serde_yaml::from_str("from: '17:00'\nto: '07:30'\n").unwrap();
        assert!(a.holds(None, 17 * 60));
        assert!(a.holds(None, 3 * 60));
        assert!(!a.holds(None, 7 * 60 + 30));
        assert!(!a.holds(None, 12 * 60));
    }

    #[test]
    fn tag_or_window_is_enough() {
        let a: ExpectedAbsence =
            serde_yaml::from_str("tag: night\nfrom: '22:00'\nto: '06:00'\n").unwrap();
        assert!(a.holds(Some(true), 12 * 60));
        assert!(a.holds(Some(false), 23 * 60));
        assert!(a.holds(None, 23 * 60));
        assert!(!a.holds(Some(false), 12 * 60));
    }

    #[test]
    fn a_wrong_or_half_window_never_holds() {
        for yaml in [
            "from: '25:00'\nto: '06:00'\n",
            "from: '22:00'\n",
            "to: '06:00'\n",
            "from: '05:00'\nto: '05:00'\n",
        ] {
            let a: ExpectedAbsence = serde_yaml::from_str(yaml).unwrap();
            assert!(
                (0..crate::daily_window::MINUTES_PER_DAY).all(|m| !a.holds(None, m)),
                "{yaml}"
            );
        }
    }

    #[test]
    fn the_tag_name_is_made_in_one_place() {
        assert_eq!(tag_expected_absence("inv"), "inv.expected_absence");
    }
}
