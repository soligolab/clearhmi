//! Il plugin Modbus, TCP e RTU (Fase 3 del piano tag, 04-10-2026).
//!
//! Prima: un holding register per tag, letto come `u16`; un errore qualsiasi
//! chiudeva la sessione, e la sorgente aspettava il watchdog del supervisore.
//! Ora:
//! - le quattro aree (holding, input, coil, discrete input), scelta per mappatura;
//! - il numero di registri e la decodifica dal **tipo dichiarato** del tag, e una
//!   radice composita (istanza di un tipo, array) letta come **un blocco**, una
//!   foglia per pezzo ([`codec`]); i nomi di tipo storici leggono come prima;
//! - l'ordine di parole e byte dalla sorgente;
//! - un registro che risponde con un'eccezione marca Bad **i suoi** tag e il giro
//!   continua; una connessione persa marca Bad tutto e si riapre con
//!   [`hmi_core::riconnessione::con_attesa`];
//! - la scrittura su una foglia scrive solo i suoi registri.
//!
//! Bus e dispositivi (04-10-2026): una sorgente è un **bus** (una porta seriale,
//! un indirizzo TCP) con più **dispositivi** (unit id), interrogati a turno da
//! una sola sessione, ognuno col suo ordine, intervallo e timeout. Uno slave che
//! non risponde marca Bad i suoi tag e basta; il bus si riapre solo per un
//! guasto di trasporto o se tutti i dispositivi tacciono.
//!
//! Statically linked for the PoC. Dynamic .so loading via a C ABI is deferred
//! until third-party plugin support is needed (OPEN_QUESTIONS Q3).

pub mod codec;
pub mod messa_in_servizio;
pub mod prestito;
pub mod solarman;
pub mod test_read;
pub mod trama_rtu;
pub mod trasporti;

use hmi_core::stato_sorgenti::{Collegamento, StatoSorgenti};
use hmi_core::{
    AreaModbus, BloccoModbus, DispositivoModbus, ModbusRtuConfig, ModbusTcpConfig, ModoTesti,
    OrdineModbus, RegisterMapping, TagDb, TagQuality, TagValue, TagWriteBus, TestiRegistro,
    TrasportoTcp, WriteRequest,
};
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::Arc,
    time::Duration,
};
use tokio::sync::{mpsc, Mutex};
use tokio::time::Instant;
use tokio_modbus::prelude::*;
use tokio_serial::{DataBits, Parity, SerialPortBuilderExt, StopBits};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use codec::Slot;
use serde::Serialize;

/// Giri consecutivi in cui **nessuna** mappatura di un dispositivo ha risposto:
/// allora non è un registro sbagliato, è il dispositivo che non c'è. Se tacciono
/// così **tutti** i dispositivi del bus, si riconnette.
const GIRI_MUTI_PER_RICONNETTERE: u32 = 3;

/// Giri consecutivi senza risposta prima di **dirlo** (07-11-2026). Una risposta
/// persa ogni tanto è normale per certi dispositivi — la chiavetta Solarman
/// dell'inverter di casa ne perde una ogni minuto o due — e scriverla come
/// guasto riempiva il registro di WARN e di «risponde di nuovo» dieci secondi
/// dopo: mille righe a notte, tutto l'anello del pannello.
const GIRI_PER_DIRLO: u32 = 3;

/// Muto da così tanto, un dispositivo si interroga più di rado: è spento (un
/// inverter di notte), non in difficoltà.
const ASSENZA_LUNGA: Duration = Duration::from_secs(5 * 60);
/// L'intervallo di un dispositivo assente da più di [`ASSENZA_LUNGA`].
const INTERVALLO_ASSENTE: Duration = Duration::from_secs(60);

/// INFO, o DEBUG se `quieto`: le righe di connessione di un bus i cui
/// dispositivi sono tutti assenti, e già detti, non si ripetono a ogni
/// riconnessione (07-11-2026).
macro_rules! racconta {
    ($quieto:expr, $($t:tt)*) => {
        if $quieto { debug!($($t)*) } else { info!($($t)*) }
    };
}

/// Una durata in parole brevi, per il registro: «40 s», «12 min», «14 h 5 min».
pub fn durata_breve(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=89 => format!("{s} s"),
        90..=5399 => format!("{} min", (s + 30) / 60),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// Cosa si è già detto nel registro di un dispositivo (07-11-2026): gli errori
/// detti una volta sola, e i silenzi che diventano un avviso solo dopo
/// [`GIRI_PER_DIRLO`] giri di fila.
#[derive(Debug, Default)]
pub struct Errori {
    detti: HashSet<String>,
    /// Giri muti di fila, e da quando.
    silenzi: HashMap<String, (u32, Instant)>,
    /// Since when an error answer was said (22-11-2026): the recovery line
    /// said «dopo 0 s» for a block that answered with errors for 11 s.
    errori_dal: HashMap<String, Instant>,
}

impl Errori {
    /// Un errore che si dice subito (una risposta d'errore del dispositivo, un
    /// valore fuori dai limiti): `true` la prima volta.
    pub fn errore(&mut self, k: impl Into<String>) -> bool {
        let k = k.into();
        self.errori_dal
            .entry(k.clone())
            .or_insert_with(Instant::now);
        self.detti.insert(k)
    }

    /// Un giro senza risposta: `true` al giro in cui va detto.
    pub fn silenzio(&mut self, k: &str) -> bool {
        let n = {
            let s = self
                .silenzi
                .entry(k.to_string())
                .or_insert((0, Instant::now()));
            s.0 += 1;
            s.0
        };
        n >= GIRI_PER_DIRLO && self.detti.insert(k.to_string())
    }

    /// Una risposta: se il guasto era stato detto, da quanto durava (zero per
    /// un errore senza silenzio).
    pub fn risposta(&mut self, k: &str) -> Option<Duration> {
        let muto = self.silenzi.remove(k).map(|(_, da)| da);
        let errore = self.errori_dal.remove(k);
        // The older of the two: a block that first erred and then went silent
        // has been broken since the error.
        let da = match (muto, errore) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.detti
            .remove(k)
            .then(|| da.map(|d| d.elapsed()).unwrap_or_default())
    }

    /// Detto, cioè nel registro come guasto.
    pub fn detto(&self, k: &str) -> bool {
        self.detti.contains(k)
    }

    /// The end of the expected absence (17-12-2026): the silences counted
    /// and said so far are forgotten. A block or a mapping still silent after
    /// the rest is said again after [`GIRI_PER_DIRLO`] rounds: it is the real
    /// fault. The error answers said stay said.
    pub fn forget_silences(&mut self) {
        for (k, _) in self.silenzi.drain() {
            self.detti.remove(&k);
        }
    }
}

/// Quel che arriva da una lettura.
#[derive(Debug, Clone, PartialEq)]
pub enum Letti {
    Registri(Vec<u16>),
    Bit(Vec<bool>),
}

/// Le operazioni che servono, sopra il client vero o uno finto nei test.
#[allow(async_fn_in_trait)]
pub trait Dispositivo {
    async fn leggi(&mut self, area: AreaModbus, addr: u16, n: u16) -> io::Result<Letti>;
    async fn scrivi_registri(&mut self, addr: u16, regs: &[u16]) -> io::Result<()>;
    async fn scrivi_bit(&mut self, addr: u16, bit: &[bool]) -> io::Result<()>;
    /// Il dispositivo del bus a cui vanno le richieste seguenti.
    fn imposta_unita(&mut self, unita: u8);
}

impl Dispositivo for client::Context {
    async fn leggi(&mut self, area: AreaModbus, addr: u16, n: u16) -> io::Result<Letti> {
        Ok(match area {
            AreaModbus::Holding => Letti::Registri(self.read_holding_registers(addr, n).await?),
            AreaModbus::Input => Letti::Registri(self.read_input_registers(addr, n).await?),
            AreaModbus::Coil => Letti::Bit(self.read_coils(addr, n).await?),
            AreaModbus::Discrete => Letti::Bit(self.read_discrete_inputs(addr, n).await?),
        })
    }
    async fn scrivi_registri(&mut self, addr: u16, regs: &[u16]) -> io::Result<()> {
        match regs {
            [r] => self.write_single_register(addr, *r).await,
            _ => self.write_multiple_registers(addr, regs).await,
        }
    }
    async fn scrivi_bit(&mut self, addr: u16, bit: &[bool]) -> io::Result<()> {
        match bit {
            [b] => self.write_single_coil(addr, *b).await,
            _ => self.write_multiple_coils(addr, bit).await,
        }
    }
    fn imposta_unita(&mut self, unita: u8) {
        self.set_slave(Slave(unita));
    }
}

/// Un errore di **trasporto** (la connessione non c'è più) e non una risposta
/// del dispositivo: un'eccezione Modbus arriva come `ErrorKind::Other`.
pub fn e_trasporto(e: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(
        e.kind(),
        BrokenPipe
            | ConnectionReset
            | ConnectionAborted
            | NotConnected
            | UnexpectedEof
            | ConnectionRefused
    )
}

/// Una mappatura col suo layout, calcolato dal tipo dichiarato.
#[derive(Debug, Clone)]
pub struct Mappatura {
    pub tag: String,
    pub area: AreaModbus,
    pub address: u16,
    pub scale: f64,
    pub slots: Vec<Slot>,
    /// Il tipo sul filo, se la mappatura lo dichiara (catalogo, 04-10-2026).
    pub formato: Option<hmi_core::TipoScalare>,
    /// Un bit di un registro.
    pub bit: Option<u8>,
    pub sola_lettura: bool,
    /// I limiti di plausibilità (01-11-2026).
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Il testo al posto del numero.
    pub testi: Option<TestiRegistro>,
}

/// Il layout di ogni mappatura, dai tipi e dalle forme che il `TagDb` conosce
/// adesso (un salvataggio delle Variabili li cambia senza riavviare la sorgente).
pub async fn prepara(db: &TagDb, registri: &[RegisterMapping]) -> Vec<Mappatura> {
    let mut out = Vec::with_capacity(registri.len());
    for r in registri {
        // Formato sul filo o bit (catalogo, 04-10-2026): un registro (o il
        // formato) letto così, qualunque sia il tipo del tag.
        let formato = r.formato.as_deref().and_then(hmi_core::TipoScalare::parse);
        if r.bit.is_some() || formato.is_some() {
            let tipo = if r.bit.is_some() {
                hmi_core::TipoScalare::U16
            } else {
                formato.clone().unwrap()
            };
            let n = tipo.registri();
            out.push(Mappatura {
                tag: r.tag.clone(),
                area: r.area,
                address: r.address,
                scale: r.scale,
                slots: vec![Slot {
                    percorso: r.tag.clone(),
                    tipo: Some(tipo),
                    offset: 0,
                    n,
                }],
                formato: if r.bit.is_some() { None } else { formato },
                bit: r.bit,
                sola_lettura: r.sola_lettura,
                min: r.min,
                max: r.max,
                testi: r.testi.clone(),
            });
            continue;
        }
        let foglie: Vec<(String, hmi_core::TipoScalare)> = match db.forma(&r.tag).await {
            Some(f) => f
                .foglie(&r.tag, &[])
                .into_iter()
                .map(|f| (f.percorso, f.tipo))
                .collect(),
            None => Vec::new(),
        };
        let tipo_piatto = if foglie.is_empty() {
            codec::tipo_effettivo(db.tipo_dichiarato(&r.tag).await.as_deref())
        } else {
            None
        };
        out.push(Mappatura {
            tag: r.tag.clone(),
            area: r.area,
            address: r.address,
            scale: r.scale,
            slots: codec::layout(&r.tag, tipo_piatto, &foglie, r.area.a_bit()),
            formato: None,
            bit: None,
            sola_lettura: r.sola_lettura,
            min: r.min,
            max: r.max,
            testi: r.testi.clone(),
        });
    }
    out
}

async fn marca_bad(db: &TagDb, m: &Mappatura) {
    for s in &m.slots {
        db.marca_qualita(&s.percorso, TagQuality::Bad).await;
    }
}

/// What happens to the tags of a mapping that does not answer, said in the
/// log line: `Bad` at once, or uncertain for the tolerance first (collaudo of
/// 2.26.0-rc.23: the line said «Bad» while the tags were `Uncertain`).
fn destino_dei_tag(rounds: u32) -> String {
    if rounds == 0 {
        "Bad".into()
    } else {
        format!("incerti per {rounds} giri, poi Bad")
    }
}

/// How many missed rounds a mapping may have before its tags go `Bad`
/// (`tolerance_rounds`, 21-11-2026).
///
/// A Solarman stick loses one reply every 30-90 s; each lost reply used to
/// send the tags to `Bad` for one round, leaving holes in the history and
/// tiles that blinked. Within the tolerance the last value stays, marked
/// `Uncertain` (not fresh); past it, `Bad` as before. Zero = as before.
///
/// During the expected absence of the source (17-12-2026, plan
/// `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`) the tolerance
/// has no end: the last value stays, `Uncertain`, and never goes `Bad`. At the
/// end of the rest the counts start again from zero.
#[derive(Debug, Default, Clone)]
pub struct Tolerance {
    pub rounds: u32,
    missed: HashMap<String, u32>,
    resting: bool,
}

impl Tolerance {
    pub fn new(rounds: u32) -> Self {
        Self {
            rounds,
            missed: HashMap::new(),
            resting: false,
        }
    }

    /// The source is (or is no longer) in its expected absence. Called
    /// before each round and at each fall of the session.
    pub fn set_resting(&mut self, resting: bool) {
        if self.resting && !resting {
            self.missed.clear();
        }
        self.resting = resting;
    }

    /// The mapping did not answer this round.
    async fn missed(&mut self, db: &TagDb, m: &Mappatura) {
        let n = self.missed.entry(m.tag.clone()).or_insert(0);
        *n += 1;
        let quality = if self.resting || *n <= self.rounds {
            TagQuality::Uncertain
        } else {
            TagQuality::Bad
        };
        for s in &m.slots {
            db.marca_qualita(&s.percorso, quality.clone()).await;
        }
    }

    /// The mapping answered: the count starts again.
    fn answered(&mut self, tag: &str) {
        self.missed.remove(tag);
    }
}

/// Com'è andato un giro su un dispositivo.
#[derive(Debug, Default)]
pub struct EsitoGiro {
    /// Mappature che hanno risposto.
    pub risposte: usize,
    /// Mappature (o blocchi) chiesti in questo giro: un giro in cui tocca solo
    /// a blocchi lenti non chiede niente, e non vuol dire che il dispositivo
    /// taccia.
    pub chieste: usize,
    /// Il primo errore del giro, per lo stato del dispositivo.
    pub errore: Option<String>,
    /// I contatori di diagnostica del giro (01-11-2026).
    pub diagnostica: Diagnostica,
}

/// Cosa è andato storto, contato (01-11-2026).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Diagnostica {
    /// Richieste senza risposta nel tempo massimo.
    pub timeout: u64,
    /// Risposte arrivate rotte (CRC, checksum, pezzi mescolati) anche dopo i tentativi.
    pub risposte_rotte: u64,
    /// Valori fuori dai limiti di plausibilità.
    pub non_plausibili: u64,
}

impl Diagnostica {
    fn somma(&mut self, o: Diagnostica) {
        self.timeout += o.timeout;
        self.risposte_rotte += o.risposte_rotte;
        self.non_plausibili += o.non_plausibili;
    }
}

/// Il blocco che contiene per intero `n` registri da `addr` nell'area `area`.
fn blocco_di(blocchi: &[BloccoModbus], area: AreaModbus, addr: u16, n: u16) -> Option<usize> {
    let fine = addr as u32 + n.max(1) as u32 - 1;
    blocchi
        .iter()
        .position(|b| b.area == area && addr >= b.da && fine <= b.a as u32)
}

/// Il pezzo di un blocco letto che serve a una mappatura.
pub(crate) fn ritaglia(l: &Letti, da: u16, addr: u16, n: u16) -> Option<Letti> {
    let (a, b) = ((addr - da) as usize, (addr - da) as usize + n as usize);
    match l {
        Letti::Registri(r) if r.len() >= b => Some(Letti::Registri(r[a..b].to_vec())),
        Letti::Bit(x) if x.len() >= b => Some(Letti::Bit(x[a..b].to_vec())),
        _ => None,
    }
}

/// Fuori dai limiti di plausibilità? Solo i numeri.
fn fuori_limiti(m: &Mappatura, v: &TagValue) -> bool {
    let x = match v {
        TagValue::Float(f) => *f,
        TagValue::Int(i) => *i as f64,
        _ => return false,
    };
    m.min.is_some_and(|lo| x < lo) || m.max.is_some_and(|hi| x > hi)
}

/// Il testo di un numero: la voce del valore, o le voci dei bit accesi.
pub fn testo_di(testi: &TestiRegistro, v: &TagValue) -> TagValue {
    let n = match v {
        TagValue::Int(i) => *i as u32,
        TagValue::Float(f) => f.round() as u32,
        TagValue::Bool(b) => *b as u32,
        altro => return altro.clone(),
    };
    TagValue::Str(match testi.modo {
        ModoTesti::Valore => testi.voci.get(&n).cloned().unwrap_or_else(|| n.to_string()),
        ModoTesti::Bit => (0..32)
            .filter(|b| n & (1 << b) != 0)
            .map(|b| {
                testi
                    .voci
                    .get(&b)
                    .cloned()
                    .unwrap_or_else(|| format!("bit {b}"))
            })
            .collect::<Vec<_>>()
            .join("; "),
    })
}

/// Un errore di lettura che non è di trasporto, per i contatori.
fn conta(d: &mut Diagnostica, esito: &Result<io::Result<Letti>, tokio::time::error::Elapsed>) {
    match esito {
        Err(_) => d.timeout += 1,
        Ok(Err(e)) if e.kind() == io::ErrorKind::InvalidData => d.risposte_rotte += 1,
        _ => {}
    }
}

/// Un giro di lettura su un dispositivo. `Err` solo per un guasto di
/// trasporto: chi chiama chiude la sessione e riconnette.
///
/// Prima i **blocchi** che toccano a questo giro (`giro % ogni == 0`), una
/// richiesta ciascuno; poi le mappature: quella che cade in un blocco si serve
/// da lì (e se il blocco non tocca a questo giro, resta com'è), le altre
/// chiedono per sé come sempre.
///
/// `quiet`: the source is in its expected absence (17-12-2026, phase P3a). A
/// block or a mapping that does not answer goes to DEBUG and is not counted
/// in `in_errore`; the line «risponde di nuovo» goes to DEBUG. The tags and
/// the error answers (the device answered) do not change.
#[allow(clippy::too_many_arguments)]
pub async fn leggi_giro<D: Dispositivo>(
    dev: &mut D,
    db: &TagDb,
    mappature: &[Mappatura],
    ordine: OrdineModbus,
    timeout: Duration,
    in_errore: &mut Errori,
    sorgente: &str,
    blocchi: &[BloccoModbus],
    giro: u64,
    tolerance: &mut Tolerance,
    quiet: bool,
) -> anyhow::Result<EsitoGiro> {
    let mut esito_giro = EsitoGiro::default();
    // I blocchi del giro: `None` = non tocca a questo giro, `Some(None)` =
    // chiesto e non risposto.
    let mut letti_blocchi: Vec<Option<Option<Letti>>> = Vec::with_capacity(blocchi.len());
    for b in blocchi {
        if !giro.is_multiple_of(b.ogni.max(1) as u64) {
            letti_blocchi.push(None);
            continue;
        }
        esito_giro.chieste += 1;
        let n = b.a.saturating_sub(b.da) + 1;
        let esito = tokio::time::timeout(timeout, dev.leggi(b.area, b.da, n)).await;
        conta(&mut esito_giro.diagnostica, &esito);
        letti_blocchi.push(Some(match esito {
            Ok(Ok(l)) => Some(l),
            Ok(Err(e)) if e_trasporto(&e) => return Err(anyhow::anyhow!("lettura del blocco @{}..{}: {e}", b.da, b.a)),
            Ok(Err(e)) => {
                let chiave = format!("blocco@{}", b.da);
                if in_errore.errore(chiave) {
                    warn!(source = %sorgente, da = b.da, a = b.a, "Modbus: il blocco risponde con un errore: {e} — i suoi tag {}", destino_dei_tag(tolerance.rounds));
                }
                esito_giro.errore.get_or_insert_with(|| format!("blocco @{}..{}: {e}", b.da, b.a));
                None
            }
            Err(_) => {
                let chiave = format!("blocco@{}", b.da);
                if quiet {
                    debug!(source = %sorgente, da = b.da, a = b.a, "Modbus: block did not answer in {} ms (expected absence)", timeout.as_millis());
                } else if in_errore.silenzio(&chiave) {
                    warn!(source = %sorgente, da = b.da, a = b.a, "Modbus: il blocco non risponde da {GIRI_PER_DIRLO} giri (timeout {} ms) — i suoi tag {}", timeout.as_millis(), destino_dei_tag(tolerance.rounds));
                } else if !in_errore.detto(&chiave) {
                    debug!(source = %sorgente, da = b.da, a = b.a, "Modbus: il blocco non ha risposto in {} ms", timeout.as_millis());
                }
                esito_giro.errore.get_or_insert_with(|| format!("nessuna risposta in {} ms", timeout.as_millis()));
                None
            }
        }));
        if letti_blocchi
            .last()
            .is_some_and(|l| l.as_ref().is_some_and(Option::is_some))
        {
            if let Some(d) = in_errore.risposta(&format!("blocco@{}", b.da)) {
                racconta!(quiet, source = %sorgente, da = b.da, "Modbus: il blocco risponde di nuovo, dopo {}", durata_breve(d));
            }
        }
    }
    // Una lettura per blocco in un giro: dieci bit della stessa word sono una
    // richiesta sola (catalogo, 04-10-2026).
    let mut cache: HashMap<(AreaModbus, u16, u16), Letti> = HashMap::new();
    // E i blocchi che nel giro non hanno risposto: sedici bit di una word muta
    // erano sedici attese da un secondo (collaudo sul TC620, 04-10-2026).
    let mut muti: HashSet<(AreaModbus, u16, u16)> = HashSet::new();
    for m in mappature {
        let n = codec::totale(&m.slots);
        let letti = if let Some(i) = blocco_di(blocchi, m.area, m.address, n) {
            match &letti_blocchi[i] {
                None => continue,
                Some(None) => {
                    tolerance.missed(db, m).await;
                    continue;
                }
                Some(Some(l)) => match ritaglia(l, blocchi[i].da, m.address, n) {
                    Some(l) => l,
                    None => {
                        tolerance.missed(db, m).await;
                        continue;
                    }
                },
            }
        } else {
            let chiave = (m.area, m.address, n);
            if muti.contains(&chiave) {
                tolerance.missed(db, m).await;
                continue;
            }
            let esito = match cache.get(&chiave) {
                Some(l) => Ok(Ok(l.clone())),
                None => {
                    esito_giro.chieste += 1;
                    let e = tokio::time::timeout(timeout, dev.leggi(m.area, m.address, n)).await;
                    conta(&mut esito_giro.diagnostica, &e);
                    e
                }
            };
            if let Ok(Ok(l)) = &esito {
                cache.insert(chiave, l.clone());
            }
            match esito {
                Ok(Ok(l)) => l,
                Ok(Err(e)) if e_trasporto(&e) => {
                    return Err(anyhow::anyhow!("lettura di {} @{}: {e}", m.tag, m.address));
                }
                Ok(Err(e)) => {
                    muti.insert(chiave);
                    if in_errore.errore(m.tag.clone()) {
                        warn!(source = %sorgente, tag = %m.tag, address = m.address, "Modbus: il dispositivo risponde con un errore: {e} — tag {}, gli altri continuano", destino_dei_tag(tolerance.rounds));
                    }
                    esito_giro
                        .errore
                        .get_or_insert_with(|| format!("{} @{}: {e}", m.tag, m.address));
                    tolerance.missed(db, m).await;
                    continue;
                }
                Err(_) => {
                    muti.insert(chiave);
                    if quiet {
                        debug!(source = %sorgente, tag = %m.tag, address = m.address, "Modbus: no answer in {} ms (expected absence)", timeout.as_millis());
                    } else if in_errore.silenzio(&m.tag) {
                        warn!(source = %sorgente, tag = %m.tag, address = m.address, "Modbus: nessuna risposta da {GIRI_PER_DIRLO} giri (timeout {} ms) — tag {}", timeout.as_millis(), destino_dei_tag(tolerance.rounds));
                    } else if !in_errore.detto(&m.tag) {
                        debug!(source = %sorgente, tag = %m.tag, address = m.address, "Modbus: nessuna risposta in {} ms", timeout.as_millis());
                    }
                    esito_giro.errore.get_or_insert_with(|| {
                        format!("nessuna risposta in {} ms", timeout.as_millis())
                    });
                    tolerance.missed(db, m).await;
                    continue;
                }
            }
        };
        esito_giro.risposte += 1;
        tolerance.answered(&m.tag);
        if let Some(d) = in_errore.risposta(&m.tag) {
            racconta!(quiet, source = %sorgente, tag = %m.tag, "Modbus: la mappatura risponde di nuovo, dopo {}", durata_breve(d));
        }
        for s in &m.slots {
            let valore = decode_slot(&letti, s, m.bit, m.formato.as_ref(), ordine, m.scale);
            match valore {
                Ok(v) if fuori_limiti(m, &v) => {
                    esito_giro.diagnostica.non_plausibili += 1;
                    if in_errore.errore(format!("plausibile:{}", s.percorso)) {
                        warn!(source = %sorgente, tag = %s.percorso, valore = ?v, min = ?m.min, max = ?m.max,
                            "Modbus: valore fuori dai limiti di plausibilità — tag Bad (registro o mappa sbagliati?)");
                    }
                    db.marca_qualita(&s.percorso, TagQuality::Bad).await;
                }
                Ok(v) => {
                    in_errore.risposta(&format!("plausibile:{}", s.percorso));
                    let v = match &m.testi {
                        Some(t) => testo_di(t, &v),
                        None => v,
                    };
                    db.ingest(s.percorso.clone(), v, TagQuality::Good).await
                }
                Err(e) => {
                    warn!(source = %sorgente, tag = %s.percorso, "Modbus: non decodificabile: {e}");
                    db.marca_qualita(&s.percorso, TagQuality::Bad).await;
                }
            }
        }
    }
    Ok(esito_giro)
}

/// The value of one slot from what the device answered: a bit of a register,
/// a declared wire format, the declared type, or a coil. The same rule for the
/// read round and for the test read ([`test_read`]): one place only.
pub fn decode_slot(
    letti: &Letti,
    s: &Slot,
    bit: Option<u8>,
    formato: Option<&hmi_core::TipoScalare>,
    ordine: OrdineModbus,
    scale: f64,
) -> Result<TagValue, String> {
    let (a, b) = (s.offset as usize, (s.offset + s.n) as usize);
    match letti {
        Letti::Registri(r) if r.len() >= b && bit.is_some() => {
            Ok(TagValue::Bool(codec::estrai_bit(r[a], bit.unwrap_or(0))))
        }
        Letti::Registri(r) if r.len() >= b && formato.is_some() => {
            codec::decodifica_formato(formato.unwrap(), &r[a..b], ordine, scale)
        }
        Letti::Registri(r) if r.len() >= b => {
            codec::decodifica(s.tipo.as_ref(), &r[a..b], ordine, scale)
        }
        Letti::Bit(x) if x.len() > a => Ok(codec::decodifica_bit(s.tipo.as_ref(), x[a])),
        _ => Err("risposta più corta del blocco".into()),
    }
}

/// Gli slot da scrivere per una richiesta del bus, con il valore di ciascuno.
/// `percorso` è ciò che il bus aggiunge alla radice (`.velocita`, `[2]`).
pub fn da_scrivere(
    m: &Mappatura,
    percorso: Option<&str>,
    valore: &TagValue,
) -> Result<Vec<(Slot, TagValue)>, String> {
    match percorso {
        Some(p) => {
            let pieno = format!("{}{p}", m.tag);
            m.slots
                .iter()
                .find(|s| s.percorso == pieno)
                .map(|s| vec![(s.clone(), valore.clone())])
                .ok_or_else(|| format!("«{pieno}» non è una parte di questa mappatura"))
        }
        None if m.slots.len() == 1 => Ok(vec![(m.slots[0].clone(), valore.clone())]),
        None => m
            .slots
            .iter()
            .map(|s| {
                let rel = s.percorso.strip_prefix(m.tag.as_str()).unwrap_or("");
                let seg = hmi_core::percorso::parse_segmenti(rel).ok_or("percorso non valido")?;
                let v = hmi_core::percorso::leggi(valore, &seg)
                    .ok_or_else(|| format!("il valore non ha «{}»", s.percorso))?
                    .clone();
                Ok((s.clone(), v))
            })
            .collect(),
    }
}

/// A request that does not answer within `timeout` comes back as
/// `ErrorKind::TimedOut` (17-12-2026). Before, a tag write on RTU had no
/// timeout: a silent device held the whole bus until a stop, and the tags of
/// the other devices stayed `Good` with an old value.
async fn entro<T>(
    timeout: Duration,
    f: impl std::future::Future<Output = io::Result<T>>,
) -> io::Result<T> {
    match tokio::time::timeout(timeout, f).await {
        Ok(r) => r,
        Err(_) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("nessuna risposta in {} ms", timeout.as_millis()),
        )),
    }
}

/// Una scrittura dal bus. `Err` solo per un guasto di trasporto; `Ok(n)` con
/// `n` le richieste rimaste senza risposta in `timeout` (17-12-2026): non si
/// ripetono, e il chiamante le conta nella diagnostica.
#[allow(clippy::too_many_arguments)]
pub async fn scrivi<D: Dispositivo>(
    dev: &mut D,
    db: &TagDb,
    mappature: &[Mappatura],
    ordine: OrdineModbus,
    timeout: Duration,
    req: WriteRequest,
    sorgente: &str,
) -> anyhow::Result<u64> {
    let (tag, percorso, valore) = req;
    let Some(m) = mappature.iter().find(|m| m.tag == tag) else {
        return Ok(0);
    };
    if !m.area.scrivibile() || m.sola_lettura {
        warn!(source = %sorgente, %tag, area = ?m.area, "Modbus: scrittura rifiutata, registro di sola lettura");
        return Ok(0);
    }
    if let Some(bit) = m.bit {
        return scrivi_bit_di_registro(dev, db, m, bit, &valore, timeout, sorgente).await;
    }
    let pezzi = match da_scrivere(m, percorso.as_deref(), &valore) {
        Ok(p) => p,
        Err(e) => {
            warn!(source = %sorgente, %tag, "Modbus: scrittura rifiutata: {e}");
            return Ok(0);
        }
    };
    let mut senza_risposta = 0;
    for (slot, v) in pezzi {
        let addr = m.address + slot.offset;
        let (esito, eco) = if m.area.a_bit() {
            match codec::codifica_bit(&v) {
                Ok(b) => (
                    entro(timeout, dev.scrivi_bit(addr, &[b])).await,
                    Ok(codec::decodifica_bit(slot.tipo.as_ref(), b)),
                ),
                Err(e) => {
                    warn!(source = %sorgente, tag = %slot.percorso, "Modbus: scrittura rifiutata: {e}");
                    continue;
                }
            }
        } else {
            let codificato = match &m.formato {
                Some(f) => codec::codifica_formato(f, &v, ordine, m.scale),
                None => codec::codifica(slot.tipo.as_ref(), &v, ordine, m.scale),
            };
            match codificato {
                Ok(regs) => {
                    let eco = match &m.formato {
                        Some(f) => codec::decodifica_formato(f, &regs, ordine, m.scale),
                        None => codec::decodifica(slot.tipo.as_ref(), &regs, ordine, m.scale),
                    };
                    (entro(timeout, dev.scrivi_registri(addr, &regs)).await, eco)
                }
                Err(e) => {
                    warn!(source = %sorgente, tag = %slot.percorso, "Modbus: scrittura rifiutata: {e}");
                    continue;
                }
            }
        };
        match esito {
            // L'eco è ciò che il dispositivo ha adesso, decodificato come la
            // lettura: lo stesso percorso, quindi la stessa scala, una volta.
            Ok(()) => {
                if let Ok(e) = eco {
                    db.ingest(slot.percorso.clone(), e, TagQuality::Good).await;
                }
                info!(source = %sorgente, tag = %slot.percorso, addr, "Modbus: scrittura OK");
            }
            Err(e) if e_trasporto(&e) => {
                return Err(anyhow::anyhow!(
                    "scrittura di {} @{addr}: {e}",
                    slot.percorso
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                senza_risposta += 1;
                warn!(source = %sorgente, tag = %slot.percorso, addr, "Modbus: il dispositivo non risponde alla scrittura: {e}")
            }
            Err(e) => {
                warn!(source = %sorgente, tag = %slot.percorso, addr, "Modbus: il dispositivo rifiuta la scrittura: {e}")
            }
        }
    }
    Ok(senza_risposta)
}

/// La scrittura di un bit dentro un registro: si legge il registro, si cambia
/// il bit, si riscrive. Fra la lettura e la scrittura il dispositivo può aver
/// cambiato un altro bit della stessa word: è il limite del leggi-modifica-
/// scrivi su Modbus, che non ha una scrittura di bit nei registri.
#[allow(clippy::too_many_arguments)]
async fn scrivi_bit_di_registro<D: Dispositivo>(
    dev: &mut D,
    db: &TagDb,
    m: &Mappatura,
    bit: u8,
    valore: &TagValue,
    timeout: Duration,
    sorgente: &str,
) -> anyhow::Result<u64> {
    let acceso = match codec::codifica_bit(valore) {
        Ok(b) => b,
        Err(e) => {
            warn!(source = %sorgente, tag = %m.tag, "Modbus: scrittura rifiutata: {e}");
            return Ok(0);
        }
    };
    let prima = match entro(timeout, dev.leggi(m.area, m.address, 1)).await {
        Ok(Letti::Registri(r)) if !r.is_empty() => r[0],
        Ok(_) => return Ok(0),
        Err(e) if e_trasporto(&e) => {
            return Err(anyhow::anyhow!("lettura di {} @{}: {e}", m.tag, m.address))
        }
        Err(e) if e.kind() == io::ErrorKind::TimedOut => {
            warn!(source = %sorgente, tag = %m.tag, "Modbus: il dispositivo non risponde alla lettura prima della scrittura del bit: {e}");
            return Ok(1);
        }
        Err(e) => {
            warn!(source = %sorgente, tag = %m.tag, "Modbus: il dispositivo rifiuta la lettura prima della scrittura del bit: {e}");
            return Ok(0);
        }
    };
    let dopo = codec::imposta_bit(prima, bit, acceso);
    match entro(timeout, dev.scrivi_registri(m.address, &[dopo])).await {
        Ok(()) => {
            db.ingest(m.tag.clone(), TagValue::Bool(acceso), TagQuality::Good)
                .await;
            info!(source = %sorgente, tag = %m.tag, addr = m.address, bit, "Modbus: scrittura del bit OK");
            Ok(0)
        }
        Err(e) if e_trasporto(&e) => Err(anyhow::anyhow!(
            "scrittura di {} @{}: {e}",
            m.tag,
            m.address
        )),
        Err(e) if e.kind() == io::ErrorKind::TimedOut => {
            warn!(source = %sorgente, tag = %m.tag, "Modbus: il dispositivo non risponde alla scrittura del bit: {e}");
            Ok(1)
        }
        Err(e) => {
            warn!(source = %sorgente, tag = %m.tag, "Modbus: il dispositivo rifiuta la scrittura del bit: {e}");
            Ok(0)
        }
    }
}

/// Un dispositivo del bus durante una sessione: la sua configurazione e il suo
/// stato di lettura.
#[derive(Debug)]
pub struct Unita {
    pub unit_id: u8,
    pub ordine: OrdineModbus,
    pub timeout: Duration,
    pub intervallo: Duration,
    pub registri: Vec<RegisterMapping>,
    pub setup: Vec<hmi_core::ParametroSetup>,
    /// Il setup è stato applicato **in questa sessione**: si rifà a ogni
    /// ricollegamento, perché è il momento in cui un modulo può essere stato
    /// sostituito o spento.
    setup_fatto: bool,
    in_errore: Errori,
    giri_muti: u32,
    /// Da quando non risponde nessuna sua mappatura; resta fra una sessione e
    /// l'altra, perché un'assenza vera attraversa le riconnessioni.
    muto_da: Option<Instant>,
    /// L'assenza è stata detta nel registro (WARN). Never at rest (17-12-2026).
    detto_muto: bool,
    /// The absence is marked in the state of the sources (`NonRisponde`),
    /// after [`GIRI_PER_DIRLO`] silent rounds, at rest too (17-12-2026): the
    /// availability needs it, and the slowdown follows it. Outside the rest
    /// it goes with `detto_muto`.
    marked_silent: bool,
    /// The source was in its expected absence at the last round (17-12-2026):
    /// [`Unita::set_resting`] sees the end of the rest from it.
    resting: bool,
    prossimo: Instant,
    /// I blocchi letti con una richiesta sola, e il numero del giro per quelli
    /// che si leggono un giro su n (01-11-2026).
    pub blocchi: Vec<BloccoModbus>,
    giro: u64,
    /// I contatori dall'avvio della sorgente.
    pub diagnostica: Diagnostica,
    /// La sorgente li pubblica come tag (`<id>.diagnostics.*`).
    pub pubblica_diagnostica: bool,
    /// Missed rounds before `Bad` (`tolerance_rounds` of the source).
    pub tolerance: Tolerance,
}

impl Unita {
    pub fn da(d: &DispositivoModbus, poll_bus_ms: u64) -> Self {
        Self {
            unit_id: d.unit_id,
            ordine: d.ordine,
            timeout: Duration::from_millis(d.timeout_ms.max(10)),
            intervallo: Duration::from_millis(d.poll_interval_ms.unwrap_or(poll_bus_ms).max(10)),
            registri: d.registers.clone(),
            setup: d.setup.clone(),
            setup_fatto: false,
            in_errore: Errori::default(),
            giri_muti: 0,
            muto_da: None,
            detto_muto: false,
            marked_silent: false,
            resting: false,
            prossimo: Instant::now(),
            blocchi: d.blocchi.clone(),
            giro: 0,
            diagnostica: Diagnostica::default(),
            pubblica_diagnostica: false,
            tolerance: Tolerance::default(),
        }
    }

    /// Muto da abbastanza giri da far pensare che il guasto sia del bus.
    pub fn muto(&self) -> bool {
        self.giri_muti >= GIRI_MUTI_PER_RICONNETTERE
    }

    /// L'intervallo di adesso: quello suo, o [`INTERVALLO_ASSENTE`] se è
    /// assente da più di [`ASSENZA_LUNGA`].
    ///
    /// At rest too (17-12-2026): the slowdown follows the absence marked in
    /// the state, not the WARN. A silent device at rest is polled as a silent
    /// device outside the rest («interroga come sempre»): at its interval,
    /// then every minute after [`ASSENZA_LUNGA`]. Without this, a silent
    /// inverter at rest was asked at full pace all night, and on a serial
    /// line each wait for it slowed the other devices.
    pub fn intervallo_adesso(&self) -> Duration {
        match self.muto_da {
            Some(da) if self.marked_silent && da.elapsed() >= ASSENZA_LUNGA => {
                self.intervallo.max(INTERVALLO_ASSENTE)
            }
            _ => self.intervallo,
        }
    }

    /// Assente e già detto: le riconnessioni non vanno raccontate di nuovo.
    pub fn assente(&self) -> bool {
        self.detto_muto
    }

    /// The source is (or is no longer) in its expected absence (17-12-2026,
    /// phase P3a). Called before each round and at each fall of the session.
    ///
    /// At the end of the rest the counters start from zero: the tolerance,
    /// the silent rounds, the absence marked and the silences said. A device
    /// still silent is said once, after [`GIRI_PER_DIRLO`] rounds at its own
    /// interval: it is the real fault, the inverter that does not wake up.
    pub fn set_resting(&mut self, resting: bool) {
        self.tolerance.set_resting(resting);
        if self.resting && !resting {
            self.giri_muti = 0;
            self.muto_da = None;
            self.marked_silent = false;
            self.detto_muto = false;
            self.in_errore.forget_silences();
        }
        self.resting = resting;
    }

    fn possiede(&self, tag: &str) -> bool {
        self.registri.iter().any(|r| r.tag == tag)
    }
}

/// Un giro su un dispositivo: lo seleziona, legge, aggiorna il suo stato.
/// `Err` solo per un guasto di trasporto.
pub async fn giro_unita<D: Dispositivo>(
    dev: &mut D,
    db: &TagDb,
    u: &mut Unita,
    stato: &StatoSorgenti,
    sorgente: &str,
) -> anyhow::Result<()> {
    dev.imposta_unita(u.unit_id);
    let _giro = hmi_core::prestazioni::Misura::nuova(format!("sorgente.modbus.{sorgente}"));
    // The expected absence (17-12-2026, phase P3a): at rest the silence is
    // not said; the state, the tags and the pace are as always.
    let quiet = stato.is_resting(sorgente);
    u.set_resting(quiet);
    let m = prepara(db, &u.registri).await;
    let esito = leggi_giro(
        dev,
        db,
        &m,
        u.ordine,
        u.timeout,
        &mut u.in_errore,
        sorgente,
        &u.blocchi,
        u.giro,
        &mut u.tolerance,
        quiet,
    )
    .await?;
    u.giro += 1;
    u.diagnostica.somma(esito.diagnostica);
    // Il setup alla prima risposta della sessione. Un dispositivo senza
    // mappature ma con un setup lo riceve lo stesso: lì la lettura dei
    // parametri fa da prova di vita.
    if !u.setup_fatto && !u.setup.is_empty() && (esito.risposte > 0 || m.is_empty()) {
        u.setup_fatto = applica_setup(dev, u, sorgente).await?;
    }
    if m.is_empty() {
        return Ok(());
    }
    if esito.chieste == 0 {
        return Ok(());
    }
    if esito.risposte == 0 {
        u.giri_muti += 1;
        let da = *u.muto_da.get_or_insert_with(Instant::now);
        // Si dice dopo qualche giro, e una volta sola per assenza: le
        // riconnessioni in mezzo non la ripetono (07-11-2026). At rest the
        // state still says it, once; the log does not (17-12-2026).
        if u.giri_muti >= GIRI_PER_DIRLO && !u.marked_silent {
            u.marked_silent = true;
            stato.dispositivo(sorgente, u.unit_id, Collegamento::NonRisponde, esito.errore);
            if quiet {
                debug!(source = %sorgente, unit_id = u.unit_id,
                    "Modbus: the device does not answer for {} (expected absence)", durata_breve(da.elapsed()));
            } else {
                u.detto_muto = true;
                warn!(source = %sorgente, unit_id = u.unit_id,
                    "Modbus: il dispositivo non risponde da {} — i suoi tag {}, gli altri continuano; lo interrogo più di rado dopo {}",
                    durata_breve(da.elapsed()), destino_dei_tag(u.tolerance.rounds), durata_breve(ASSENZA_LUNGA));
            }
        }
    } else {
        u.giri_muti = 0;
        let assente_da = u.muto_da.take();
        u.marked_silent = false;
        // Lo stato si aggiorna sempre (una riconnessione lo segna «non
        // risponde»); il registro solo se l'assenza era stata detta.
        stato.dispositivo(sorgente, u.unit_id, Collegamento::Ok, None);
        if std::mem::take(&mut u.detto_muto) {
            racconta!(quiet, source = %sorgente, unit_id = u.unit_id, "Modbus: il dispositivo risponde di nuovo, dopo {}",
                durata_breve(assente_da.map(|d| d.elapsed()).unwrap_or_default()));
        }
    }
    Ok(())
}

/// Il configuratore dei moduli (25-10-2026): legge ogni parametro del setup,
/// lo confronta col progetto e **scrive solo quelli diversi** (decisione del
/// maintainer: vince il progetto, e non si consuma la memoria del modulo
/// riscrivendo valori uguali). Il log dice cosa è cambiato.
///
/// `Ok(true)` = fatto (anche con parametri rifiutati, che si dicono e non si
/// ritentano a ogni giro); `Ok(false)` = il dispositivo non ha risposto, si
/// riprova al prossimo giro; `Err` = la connessione è caduta.
pub async fn applica_setup<D: Dispositivo>(
    dev: &mut D,
    u: &Unita,
    sorgente: &str,
) -> anyhow::Result<bool> {
    let esiti = setup_con_esiti(dev, u.unit_id, u.timeout, &u.setup, sorgente).await?;
    Ok(!esiti.iter().any(|e| e.outcome == EsitoParametro::NoAnswer))
}

/// What happened to one setup parameter («Applica ora», 17-12-2026, plan
/// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 2).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum EsitoParametro {
    /// The module already had the project value: nothing written.
    Unchanged { value: u16 },
    /// Written: the value read before (`None` = not a register), and the new one.
    Written { old: Option<u16>, new: u16 },
    /// The module refused the read or the write (a Modbus exception).
    Refused { error: String },
    /// No answer within the timeout. After the first one the session stops
    /// asking: the parameters after it are not tried and get this too.
    NoAnswer,
}

/// One parameter and its outcome, in the order of the setup.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EsitoSetup {
    pub nome: String,
    #[serde(flatten)]
    pub outcome: EsitoParametro,
}

/// [`applica_setup`] with the outcome of each parameter, for «Applica ora»:
/// the same reads, the same writes and the same log. `Err` only for a
/// transport fault (the connection is gone).
pub async fn setup_con_esiti<D: Dispositivo>(
    dev: &mut D,
    unit_id: u8,
    timeout: Duration,
    setup: &[hmi_core::ParametroSetup],
    sorgente: &str,
) -> anyhow::Result<Vec<EsitoSetup>> {
    dev.imposta_unita(unit_id);
    let mut esiti: Vec<EsitoSetup> = Vec::with_capacity(setup.len());
    let esito = |p: &hmi_core::ParametroSetup, outcome| EsitoSetup {
        nome: p.nome.clone(),
        outcome,
    };
    let mut cambiati = 0;
    let mut rifiutati = 0;
    for p in setup {
        // One register: u16 (0..=65535) or s16 (down to -32768, written as
        // its two's complement). Anything else would be written wrapped.
        if !(i64::from(i16::MIN)..=i64::from(u16::MAX)).contains(&p.valore) {
            warn!(source = %sorgente, unit_id, parametro = %p.nome, valore = p.valore,
                "Modbus: module setup — the value does not fit one register, not written");
            rifiutati += 1;
            esiti.push(esito(
                p,
                EsitoParametro::Refused {
                    error: format!("valore {} fuori da un registro", p.valore),
                },
            ));
            continue;
        }
        let voluto = p.valore as u16;
        let letto =
            match tokio::time::timeout(timeout, dev.leggi(AreaModbus::Holding, p.indirizzo, 1))
                .await
            {
                Err(_) => break,
                Ok(Err(e)) if e_trasporto(&e) => return Err(e.into()),
                Ok(Err(e)) => {
                    warn!(source = %sorgente, unit_id, parametro = %p.nome, indirizzo = p.indirizzo,
                    "Modbus: setup del modulo — il parametro non si legge ({e}), non lo scrivo");
                    rifiutati += 1;
                    esiti.push(esito(
                        p,
                        EsitoParametro::Refused {
                            error: e.to_string(),
                        },
                    ));
                    continue;
                }
                Ok(Ok(Letti::Registri(v))) => v.first().copied(),
                Ok(Ok(Letti::Bit(_))) => None,
            };
        if letto == Some(voluto) {
            esiti.push(esito(p, EsitoParametro::Unchanged { value: voluto }));
            continue;
        }
        let dove = p.indirizzo_scrittura.unwrap_or(p.indirizzo);
        match tokio::time::timeout(timeout, dev.scrivi_registri(dove, &[voluto])).await {
            Err(_) => break,
            Ok(Err(e)) if e_trasporto(&e) => return Err(e.into()),
            Ok(Err(e)) => {
                warn!(source = %sorgente, unit_id, parametro = %p.nome, indirizzo = dove, valore = p.valore,
                    "Modbus: setup del modulo — il modulo rifiuta il valore ({e})");
                rifiutati += 1;
                esiti.push(esito(
                    p,
                    EsitoParametro::Refused {
                        error: e.to_string(),
                    },
                ));
            }
            Ok(Ok(())) => {
                info!(source = %sorgente, unit_id, parametro = %p.nome,
                    "Modbus: setup del modulo — {} da {} a {}", p.nome,
                    letto.map(|x| x.to_string()).unwrap_or_else(|| "?".into()), p.valore);
                cambiati += 1;
                esiti.push(esito(
                    p,
                    EsitoParametro::Written {
                        old: letto,
                        new: voluto,
                    },
                ));
            }
        }
    }
    if esiti.len() < setup.len() {
        // No answer: the rest is not tried (the round tries again later).
        for p in &setup[esiti.len()..] {
            esiti.push(esito(p, EsitoParametro::NoAnswer));
        }
        return Ok(esiti);
    }
    if cambiati > 0 || rifiutati > 0 {
        info!(source = %sorgente, unit_id, cambiati, rifiutati, uguali = setup.len() - cambiati - rifiutati,
            "Modbus: setup del modulo applicato");
    }
    Ok(esiti)
}

/// Una sessione sul bus: i dispositivi a turno, ognuno col suo intervallo, e le
/// scritture, finché la connessione regge.
// Eight inputs since the test reads (05-12-2026): the session owns the
// connection, and each channel into it comes from the run that opened it.
#[allow(clippy::too_many_arguments)]
pub async fn sessione<D: Dispositivo>(
    dev: D,
    sorgente: &str,
    unita: &mut [Unita],
    db: &TagDb,
    stato: &StatoSorgenti,
    write_rx: &Mutex<mpsc::Receiver<WriteRequest>>,
    test_rx: Option<&Mutex<mpsc::Receiver<test_read::Job>>>,
    cancel: &CancellationToken,
) -> anyhow::Result<()> {
    // A bus that does not lend its port (TCP) drops the request: the
    // borrower hears «not lent».
    sessione_o_prestito(
        dev, sorgente, unita, db, stato, write_rx, test_rx, cancel, false,
    )
    .await
    .map(drop)
}

/// [`sessione`] that can lend its port (17-12-2026, phase 5): with `presta`,
/// a [`prestito::Lend`] job closes the connection and ends the session with
/// `Ok(Some(lend))`. The caller serves the lend and opens the port again.
#[allow(clippy::too_many_arguments)]
pub async fn sessione_o_prestito<D: Dispositivo>(
    mut dev: D,
    sorgente: &str,
    unita: &mut [Unita],
    db: &TagDb,
    stato: &StatoSorgenti,
    write_rx: &Mutex<mpsc::Receiver<WriteRequest>>,
    test_rx: Option<&Mutex<mpsc::Receiver<test_read::Job>>>,
    cancel: &CancellationToken,
    presta: bool,
) -> anyhow::Result<Option<prestito::Lend>> {
    let mut rx = write_rx.lock().await;
    // The test reads of the IDE (05-12-2026): between two rounds, on the
    // connection the bus already has.
    let mut test_rx = match test_rx {
        Some(m) => Some(m.lock().await),
        None => None,
    };
    let mut ultima_diagnostica: Option<Diagnostica> = None;
    for u in unita.iter_mut() {
        u.prossimo = Instant::now();
        u.giri_muti = 0;
        u.setup_fatto = false;
    }
    loop {
        let prossimo = unita
            .iter()
            .map(|u| u.prossimo)
            .min()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        tokio::select! {
            _ = cancel.cancelled() => return Ok(None),
            _ = tokio::time::sleep_until(prossimo) => {
                let adesso = Instant::now();
                for u in unita.iter_mut().filter(|u| u.prossimo <= adesso) {
                    giro_unita(&mut dev, db, u, stato, sorgente).await?;
                    u.prossimo = Instant::now() + u.intervallo_adesso();
                }
                if unita.iter().any(|u| u.pubblica_diagnostica) {
                    let mut tot = Diagnostica::default();
                    unita.iter().for_each(|u| tot.somma(u.diagnostica));
                    if ultima_diagnostica != Some(tot) {
                        pubblica_diagnostica(db, sorgente, tot).await;
                        ultima_diagnostica = Some(tot);
                    }
                }
                if !unita.is_empty() && unita.iter().all(Unita::muto) {
                    return Err(anyhow::anyhow!("nessun dispositivo risponde da {GIRI_MUTI_PER_RICONNETTERE} giri"));
                }
            }
            // The jobs of the IDE: the test read (05-12-2026) and «Applica
            // ora» (17-12-2026). A transport fault ends the session.
            Some(job) = async {
                match test_rx.as_mut() {
                    Some(r) => r.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                // The port lent to the commissioning (phase 5): the
                // connection closes here, before the borrower opens the tty.
                let job = match job {
                    test_read::Job::Lend(lend) if presta && !lend.given_up() => {
                        drop(dev);
                        return Ok(Some(lend));
                    }
                    test_read::Job::Lend(_) => continue,
                    job => job,
                };
                if let Some(e) = job.serve(&mut dev, sorgente).await {
                    return Err(anyhow::anyhow!(e));
                }
            }
            Some(req) = rx.recv() => {
                let Some(u) = unita.iter_mut().find(|u| u.possiede(&req.0)) else { continue };
                dev.imposta_unita(u.unit_id);
                let m = prepara(db, &u.registri).await;
                let senza_risposta = scrivi(&mut dev, db, &m, u.ordine, u.timeout, req, sorgente).await?;
                u.diagnostica.timeout += senza_risposta;
            }
        }
    }
}

/// I nomi dei tag di diagnostica di una sorgente (01-11-2026): in inglese,
/// come ogni nome che SWS dà da sé (decisione del maintainer, 01-11-2026).
pub fn tag_diagnostica(sorgente: &str) -> [String; 3] {
    ["timeouts", "bad_replies", "implausible"].map(|c| format!("{sorgente}.diagnostics.{c}"))
}

async fn pubblica_diagnostica(db: &TagDb, sorgente: &str, d: Diagnostica) {
    let [t, r, p] = tag_diagnostica(sorgente);
    for (id, v) in [(t, d.timeout), (r, d.risposte_rotte), (p, d.non_plausibili)] {
        db.set_tipizzato(id, TagValue::Int(v as i64), TagQuality::Good)
            .await;
    }
}

/// Tutte le mappature del bus, di tutti i dispositivi.
fn tutti_i_registri(dispositivi: &[DispositivoModbus]) -> Vec<RegisterMapping> {
    dispositivi
        .iter()
        .flat_map(|d| d.registers.iter().cloned())
        .collect()
}

/// Registra le mappature sul bus: la radice basta, una scrittura su una foglia
/// arriva come radice più percorso.
async fn registra(
    bus: &TagWriteBus,
    registri: &[RegisterMapping],
) -> Mutex<mpsc::Receiver<WriteRequest>> {
    let (tx, rx) = mpsc::channel::<WriteRequest>(32);
    for r in registri {
        bus.register(r.tag.clone(), tx.clone()).await;
    }
    Mutex::new(rx)
}

/// A session that fell: one missed round for every mapping of every device
/// (decision of the maintainer, 21-11-2026: «la riconnessione è un giro di
/// tolleranza»). A Solarman stick closes the TCP session every ~30 minutes and
/// SWS reconnects in a second, but the tags went `Bad` for 5-11 s each time.
/// With no tolerance (zero rounds) this is `Bad` at once, as before.
///
/// `resting`: the source is in its expected absence (17-12-2026): the tags
/// stay `Uncertain` however many sessions fall.
async fn caduta_con_tolleranza(db: &TagDb, unita: &mut [Unita], resting: bool) {
    for u in unita.iter_mut() {
        u.set_resting(resting);
        for m in prepara(db, &u.registri).await {
            u.tolerance.missed(db, &m).await;
        }
    }
}

async fn tutti_bad(db: &TagDb, registri: &[RegisterMapping]) {
    for m in prepara(db, registri).await {
        marca_bad(db, &m).await;
    }
}

/// The connection lines of a bus go to DEBUG (17-12-2026, phase P3a): when
/// all its devices are absent and already said (07-11-2026), or when the
/// source is in its expected absence. Without the second, a transport that
/// falls at rest (the bench with the contactor open, a refused TCP port)
/// wrote two INFO lines at each reconnection.
pub fn quieto(stato: &StatoSorgenti, sorgente: &str, unita: &[Unita]) -> bool {
    stato.is_resting(sorgente) || unita.iter().all(Unita::assente)
}

/// Esegue una sessione e ne riporta l'esito nello stato del bus.
async fn con_stato(
    stato: &StatoSorgenti,
    sorgente: &str,
    r: anyhow::Result<()>,
) -> anyhow::Result<()> {
    if let Err(e) = &r {
        stato.caduta(sorgente, e.to_string());
    }
    r
}

/// Modbus TCP: sessioni una dopo l'altra finché `cancel` non scatta. Più
/// dispositivi = più unit id dietro lo stesso indirizzo (un gateway).
///
/// Il trasporto (01-11-2026) decide cosa viaggia nel socket: MBAP, la trama RTU
/// nuda, o la trama RTU in un pacchetto Solarman V5 ([`trasporti`]). L'indirizzo
/// si risolve a ogni connessione, così un nome (`inverter.casa.lan`) va bene
/// quanto un IP.
pub async fn run(
    cfg: ModbusTcpConfig,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    stato: Arc<StatoSorgenti>,
    cancel: CancellationToken,
) {
    let dispositivi = cfg.dispositivi();
    let registri = tutti_i_registri(&dispositivi);
    stato.registra(&cfg.id, dispositivi.iter().map(|d| d.unit_id.to_string()));
    let rx = registra(&bus, &registri).await;
    let prove = test_read::register(&cfg.id, test_read::endpoint_tcp(&cfg));
    if cfg.trasporto == TrasportoTcp::SolarmanV5 && cfg.seriale_logger.is_none() {
        warn!(source = %cfg.id, "Modbus: Solarman V5 senza il numero di serie della chiavetta — ferma finché non si corregge la configurazione");
        stato.caduta(
            &cfg.id,
            "manca il numero di serie della chiavetta Solarman".into(),
        );
        tutti_bad(&db, &registri).await;
        return;
    }
    let mut unita: Vec<Unita> = dispositivi
        .iter()
        .map(|d| Unita {
            pubblica_diagnostica: cfg.diagnostica,
            tolerance: Tolerance::new(cfg.tolerance_rounds as u32),
            ..Unita::da(d, cfg.poll_interval_ms)
        })
        .collect();
    let primo = unita.first().map(|u| u.unit_id).unwrap_or(cfg.unit_id);
    let unita = Mutex::new(&mut unita);
    let cap = cfg
        .reconnect_max_s
        .map(Duration::from_secs)
        .unwrap_or(hmi_core::riconnessione::ATTESA_MAX);
    hmi_core::riconnessione::con_attesa_max_quiet(
        &cfg.id,
        cap,
        cancel.clone(),
        || stato.is_resting(&cfg.id),
        || async {
            // The address of this session: the text of `host_tag`, else `host`.
            let host = host_now(&db, cfg.host_tag.as_deref(), &cfg.host).await;
            let indirizzo = format!("{host}:{}", cfg.port);
            let quieto = quieto(&stato, &cfg.id, unita.lock().await.as_slice());
            racconta!(quieto, source = %cfg.id, %indirizzo, trasporto = ?cfg.trasporto, dispositivi = dispositivi.len(), "Modbus TCP: connessione");
            let session = async {
                if host.is_empty() {
                    anyhow::bail!("no address: `host` and `host_tag` are empty");
                }
                let addr = tokio::net::lookup_host(&indirizzo)
                    .await
                    .map_err(|e| anyhow::anyhow!("indirizzo «{indirizzo}»: {e}"))?
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("indirizzo «{indirizzo}»: nessun risultato"))?;
                let (pausa, tentativi) = (cfg.pausa_ms, cfg.tentativi);
                let mut u = unita.lock().await;
                match cfg.trasporto {
                    TrasportoTcp::Mbap => {
                        let ctx = tcp::connect_slave(addr, Slave(primo))
                            .await
                            .map_err(|e| anyhow::anyhow!("connessione a {addr}: {e}"))?;
                        racconta!(quieto, source = %cfg.id, "Modbus TCP: connesso");
                        stato.bus(&cfg.id, Collegamento::Ok, None);
                        sessione(trasporti::Ritmato::nuovo(ctx, pausa, tentativi), &cfg.id, u.as_mut_slice(), &db, &stato, &rx, Some(&prove.rx), &cancel).await
                    }
                    TrasportoTcp::RtuSuTcp => {
                        let s = tokio::net::TcpStream::connect(addr)
                            .await
                            .map_err(|e| anyhow::anyhow!("connessione a {addr}: {e}"))?;
                        let ctx = rtu::connect_slave(s, Slave(primo))
                            .await
                            .map_err(|e| anyhow::anyhow!("RTU su TCP {addr}: {e}"))?;
                        racconta!(quieto, source = %cfg.id, "Modbus RTU su TCP: connesso");
                        stato.bus(&cfg.id, Collegamento::Ok, None);
                        sessione(trasporti::Ritmato::nuovo(ctx, pausa, tentativi), &cfg.id, u.as_mut_slice(), &db, &stato, &rx, Some(&prove.rx), &cancel).await
                    }
                    TrasportoTcp::SolarmanV5 => {
                        let s = tokio::net::TcpStream::connect(addr)
                            .await
                            .map_err(|e| anyhow::anyhow!("connessione a {addr}: {e}"))?;
                        let mut client = trasporti::ClientSolarman::nuovo(s, cfg.seriale_logger.unwrap_or(0), primo);
                        // Con i tentativi accesi, una lettura muta si rimanda a metà del
                        // timeout più corto: c'è ancora tempo per la seconda risposta.
                        if tentativi > 0 {
                            if let Some(t) = u.iter().map(|x| x.timeout).min() {
                                client = client.con_ripetizione(t / 2);
                            }
                        }
                        racconta!(quieto, source = %cfg.id, "Modbus su Solarman V5: connesso");
                        stato.bus(&cfg.id, Collegamento::Ok, None);
                        sessione(trasporti::Ritmato::nuovo(client, pausa, tentativi), &cfg.id, u.as_mut_slice(), &db, &stato, &rx, Some(&prove.rx), &cancel).await
                    }
                }
            };
            // A new address in `host_tag` ends the session: the next one
            // connects to the new device.
            let r = tokio::select! {
                r = session => r,
                e = host_changed(&db, cfg.host_tag.as_deref(), &cfg.host, &host) => Err(e),
            };
            con_stato(&stato, &cfg.id, r).await
        },
        || async {
            let mut u = unita.lock().await;
            caduta_con_tolleranza(&db, u.as_mut_slice(), stato.is_resting(&cfg.id)).await;
        },
    )
    .await;
}

/// The address to use now: the text of `host_tag` when it has one, else
/// `host` (09-12-2026).
pub async fn host_now(db: &TagDb, host_tag: Option<&str>, host: &str) -> String {
    if let Some(tag) = host_tag {
        if let Some(st) = db.get(tag).await {
            if let TagValue::Str(t) = st.value {
                let t = t.trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
    }
    host.trim().to_string()
}

/// Returns when the address of `host_tag` is no longer `used`; never without
/// a `host_tag`. Checked every 500 ms: a change of device is rare.
pub async fn host_changed(
    db: &TagDb,
    host_tag: Option<&str>,
    host: &str,
    used: &str,
) -> anyhow::Error {
    if host_tag.is_none() {
        return std::future::pending().await;
    }
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let now = host_now(db, host_tag, host).await;
        if now != used {
            return anyhow::anyhow!("address changed: «{used}» → «{now}»");
        }
    }
}

/// The line settings of a serial bus: parity, data bits, stop bits.
pub(crate) fn serial_settings(cfg: &ModbusRtuConfig) -> (Parity, DataBits, StopBits) {
    let parity = match cfg.parity.to_ascii_uppercase().as_str() {
        "E" => Parity::Even,
        "O" => Parity::Odd,
        _ => Parity::None,
    };
    let data_bits = if cfg.data_bits == 7 {
        DataBits::Seven
    } else {
        DataBits::Eight
    };
    let stop_bits = if cfg.stop_bits == 2 {
        StopBits::Two
    } else {
        StopBits::One
    };
    (parity, data_bits, stop_bits)
}

/// Modbus RTU (seriale): la porta si apre una volta per tutto il bus, gli
/// slave si interrogano a turno.
///
/// The bus lends its port to the commissioning of a module at another serial
/// (17-12-2026, phase 5, [`prestito`]): see [`sessioni_rtu`].
pub async fn run_rtu(
    cfg: ModbusRtuConfig,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    stato: Arc<StatoSorgenti>,
    cancel: CancellationToken,
) {
    let dispositivi = cfg.dispositivi();
    let registri = tutti_i_registri(&dispositivi);
    stato.registra(&cfg.id, dispositivi.iter().map(|d| d.unit_id.to_string()));
    let rx = registra(&bus, &registri).await;
    let prove = test_read::register_rtu(&cfg);
    let (parity, data_bits, stop_bits) = serial_settings(&cfg);
    let mut unita: Vec<Unita> = dispositivi
        .iter()
        .map(|d| Unita {
            tolerance: Tolerance::new(cfg.tolerance_rounds as u32),
            ..Unita::da(d, cfg.poll_interval_ms)
        })
        .collect();
    let primo = unita.first().map(|u| u.unit_id).unwrap_or(cfg.unit_id);
    let unita = Mutex::new(&mut unita);
    let endpoint = test_read::endpoint_rtu(&cfg);
    hmi_core::riconnessione::con_attesa_max_quiet(
        &cfg.id,
        hmi_core::riconnessione::ATTESA_MAX,
        cancel.clone(),
        || stato.is_resting(&cfg.id),
        || async {
            let cfg = &cfg;
            let n = dispositivi.len();
            let open = move |quieto: bool| async move {
                racconta!(quieto, source = %cfg.id, device = %cfg.device, baud = cfg.baud_rate, dispositivi = n, "Modbus RTU: apertura");
                let stream = tokio_serial::new(&cfg.device, cfg.baud_rate)
                    .parity(parity)
                    .data_bits(data_bits)
                    .stop_bits(stop_bits)
                    .open_native_async()
                    .map_err(|e| anyhow::anyhow!("apertura di {}: {e}", cfg.device))?;
                let ctx = rtu::connect_slave(stream, Slave(primo))
                    .await
                    .map_err(|e| anyhow::anyhow!("connessione RTU {}: {e}", cfg.device))?;
                racconta!(quieto, source = %cfg.id, "Modbus RTU: porta aperta");
                Ok(ctx)
            };
            let mut u = unita.lock().await;
            let r = sessioni_rtu(
                open,
                &cfg.id,
                &endpoint,
                u.as_mut_slice(),
                &db,
                &stato,
                &rx,
                &prove.rx,
                &cancel,
                prestito::LEND_MAX,
            )
            .await;
            con_stato(&stato, &cfg.id, r).await
        },
        || async {
            let mut u = unita.lock().await;
            caduta_con_tolleranza(&db, u.as_mut_slice(), stato.is_resting(&cfg.id)).await;
        },
    )
    .await;
}

/// The sessions of a serial bus, and the lends of its port between them
/// (17-12-2026, phase 5). `open` opens the port (`true` = all the devices
/// are absent and already said, or the source is at rest: the log lines go
/// to DEBUG, [`quieto`]).
///
/// A lend is not a fall: after it the port opens again here, without the
/// `Err` that would run the tolerance round, the backoff and the «sessione
/// caduta» line, and without the `Ok` that ends the source. `Ok` = cancelled;
/// `Err` = the port did not open, or the session fell.
// The inputs of a bus run, as `sessione` has them.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn sessioni_rtu<D, O, Fut>(
    mut open: O,
    sorgente: &str,
    endpoint: &str,
    unita: &mut [Unita],
    db: &TagDb,
    stato: &StatoSorgenti,
    write_rx: &Mutex<mpsc::Receiver<WriteRequest>>,
    test_rx: &Mutex<mpsc::Receiver<test_read::Job>>,
    cancel: &CancellationToken,
    lend_max: Duration,
) -> anyhow::Result<()>
where
    D: Dispositivo,
    O: FnMut(bool) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<D>>,
{
    loop {
        let dev = open(quieto(stato, sorgente, unita)).await?;
        stato.bus(sorgente, Collegamento::Ok, None);
        // After a lend: the devices are no longer «in commissioning».
        stato.fine_messa_in_servizio(sorgente);
        let lend = sessione_o_prestito(
            dev,
            sorgente,
            unita,
            db,
            stato,
            write_rx,
            Some(test_rx),
            cancel,
            true,
        )
        .await?;
        let Some(lend) = lend else {
            return Ok(());
        };
        let back = prestito::serve_lend(
            lend,
            sorgente,
            endpoint,
            unita,
            db,
            stato,
            write_rx,
            Some(test_rx),
            cancel,
            lend_max,
        )
        .await;
        if !back {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;
