//! The commissioning of a Modbus module (17-12-2026, plan
//! `docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md`, phase
//! 4): a new address, baud and parity written into the module, then saved.
//!
//! The runtime does not read the catalogue. The IDE compiles a recipe
//! ([`Ricetta`]) with numeric addresses and values (`messaInServizio.ts`):
//! - where the module answers now (`attuale`: address and serial);
//! - an optional identity read, that proves the right model answers;
//! - the writes, in order: address, baud code, parity code;
//! - the writes that save them (the 2000.35.021: 0xC1C0 in its COMMAND
//!   register).
//!
//! Each write is one FC06 to one register, in the order of the recipe: a
//! register between them (40004 on the 2000.35.021) is never touched, as an
//! FC16 over the range would do. Each step has its own timeout and its own
//! outcome. The first step that does not succeed stops the sequence: a save
//! after a lost write would store half a configuration.
//!
//! Three ways to the module:
//! - **a bus runs on that port at the same serial**: the job goes into its
//!   session, between two rounds;
//! - **a bus runs on that port at another serial** (phase 5): the bus lends
//!   its port ([`crate::prestito`]), the job runs on a temporary connection
//!   with the serial of the recipe, and the bus takes the port back;
//! - **no bus runs on that port**: a temporary connection with the serial of
//!   the recipe, closed after the job.
//!
//! The request is refused when another device of the bus answers at the same
//! address and serial: it would get the writes too.

use std::time::Duration;

use hmi_core::{AreaModbus, ModbusRtuConfig, ParametroSetup};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::test_read::{self, Job, LineaRtu, PortBusy};
use crate::{e_trasporto, Dispositivo, Letti};

/// The mode that takes address and serial from the running project.
pub const MODO_ATTUALI: &str = "attuali";
/// The most steps in one recipe: a module has three values and a save.
const MAX_STEPS: usize = 16;
/// The longest wait for one answer: inside a running session the job holds
/// the bus, and a silent module must not hold it for long.
const MAX_TIMEOUT_MS: u64 = 10_000;
/// The longest wait for a running bus to lend its port: the round in
/// progress ends first. The remote twin counts it in its wait
/// (`remote_modbus_commissioning`).
pub const LEND_WAIT: Duration = Duration::from_secs(10);

fn timeout_default() -> u64 {
    1000
}

/// The serial settings of a line. A field the IDE leaves out (a bus saved
/// without it) takes the default of `ModbusRtuConfig`: N, 8, 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seriale {
    pub baud_rate: u32,
    #[serde(default = "parity_default")]
    pub parity: String,
    #[serde(default = "data_bits_default")]
    pub data_bits: u8,
    #[serde(default = "stop_bits_default")]
    pub stop_bits: u8,
}

fn parity_default() -> String {
    "N".into()
}
fn data_bits_default() -> u8 {
    8
}
fn stop_bits_default() -> u8 {
    1
}

impl Seriale {
    pub fn of(cfg: &ModbusRtuConfig) -> Self {
        Self {
            baud_rate: cfg.baud_rate,
            parity: cfg.parity.clone(),
            data_bits: cfg.data_bits,
            stop_bits: cfg.stop_bits,
        }
    }

    /// The settings the port really opens with (`crate::serial_settings`):
    /// a parity other than E or O is none, 7 data bits or 8, 2 stop bits or 1.
    fn effective(&self) -> (u32, char, u8, u8) {
        let parity = match self.parity.to_ascii_uppercase().as_str() {
            "E" => 'E',
            "O" => 'O',
            _ => 'N',
        };
        let data_bits = if self.data_bits == 7 { 7 } else { 8 };
        let stop_bits = if self.stop_bits == 2 { 2 } else { 1 };
        (self.baud_rate, parity, data_bits, stop_bits)
    }

    /// The same line settings, as the port opens them: a bus saved with an
    /// empty parity runs at N, and so does a recipe with «N».
    pub fn same(&self, o: &Seriale) -> bool {
        self.effective() == o.effective()
    }

    fn check(&self, what: &str) -> Result<(), String> {
        if self.baud_rate == 0 {
            return Err(format!("{what}: baud 0"));
        }
        if !["N", "E", "O"].contains(&self.parity.to_ascii_uppercase().as_str()) {
            return Err(format!("{what}: parity «{}» is not N, E or O", self.parity));
        }
        if !matches!(self.data_bits, 7 | 8) {
            return Err(format!("{what}: {} data bits", self.data_bits));
        }
        if !matches!(self.stop_bits, 1 | 2) {
            return Err(format!("{what}: {} stop bits", self.stop_bits));
        }
        Ok(())
    }

    fn apply(&self, cfg: &mut ModbusRtuConfig) {
        cfg.baud_rate = self.baud_rate;
        cfg.parity = self.parity.clone();
        cfg.data_bits = self.data_bits;
        cfg.stop_bits = self.stop_bits;
    }
}

/// An address on a line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dove {
    pub unit_id: u8,
    pub seriale: Seriale,
}

/// The identity read: one register, and the value the right model gives.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Identita {
    pub nome: String,
    pub indirizzo: u16,
    #[serde(default)]
    pub area: AreaModbus,
    /// Absent = any answer proves the module is there.
    #[serde(default)]
    pub valore: Option<i64>,
}

/// The recipe the IDE compiles from the catalogue (`RicettaMessaInServizio`
/// in `messaInServizio.ts`). Fields the runtime does not use (`modo` aside)
/// are ignored.
#[derive(Debug, Clone, Deserialize)]
pub struct Ricetta {
    /// The mode it comes from (`dip_1_0`, `attuali`, ...).
    #[serde(default)]
    pub modo: String,
    /// Where the module answers now.
    pub attuale: Dove,
    #[serde(default)]
    pub identita: Option<Identita>,
    /// FC06 one at a time, in this order.
    pub scritture: Vec<ParametroSetup>,
    /// The writes that store the values, after `scritture`.
    #[serde(default)]
    pub salva: Vec<ParametroSetup>,
    /// When the module uses the new values: `riaccensione`, `automatico`,
    /// `subito`.
    #[serde(default)]
    pub effetto: Option<String>,
    /// Where the module answers when the new values apply.
    pub nuovo: Dove,
}

/// The request: the recipe, the device it is for, and the wait for one
/// answer.
#[derive(Debug, Clone, Deserialize)]
pub struct Commission {
    pub ricetta: Ricetta,
    /// The name of the device in the project: the address check skips it.
    #[serde(default)]
    pub dispositivo: Option<String>,
    #[serde(default = "timeout_default")]
    pub timeout_ms: u64,
}

/// The kind of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Passo {
    Identity,
    Write,
    Save,
}

/// What happened to one step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum EsitoOp {
    /// Read (the identity) or written: the value.
    Done { value: u16 },
    /// The identity register has another value: another model answers.
    Mismatch { expected: u16, value: u16 },
    /// The module answered with a Modbus exception.
    Refused { error: String },
    /// No answer within the timeout.
    NoAnswer,
    /// The connection is gone (a transport fault).
    ConnectionLost { error: String },
    /// Not tried: a step before it did not succeed.
    NotDone,
}

/// One step and its outcome, in the order of the recipe.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EsitoPasso {
    pub step: Passo,
    pub nome: String,
    /// The register read or written.
    pub indirizzo: u16,
    #[serde(flatten)]
    pub outcome: EsitoOp,
}

/// Every step succeeded.
pub fn completed(steps: &[EsitoPasso]) -> bool {
    steps
        .iter()
        .all(|s| matches!(s.outcome, EsitoOp::Done { .. }))
}

/// Why the request is refused before anything goes on the wire.
#[derive(Debug, Clone, PartialEq)]
pub enum Rifiuto {
    /// The recipe is not valid.
    Invalid(String),
    /// Another device of the bus answers at the same address and serial.
    AddressConflict { nome: String, unit_id: u8 },
    /// Another program holds the port.
    PortBusy { device: String },
}

/// The error of a commissioning: a refusal (nothing written), or a failure
/// to reach the module.
#[derive(Debug)]
pub enum Errore {
    Rifiuto(Rifiuto),
    Guasto(anyhow::Error),
}

/// The value of a write as one register, or `None`.
fn registro(v: i64) -> Option<u16> {
    u16::try_from(v).ok()
}

/// Checks the recipe before anything goes on the wire.
pub fn check(r: &Ricetta) -> Result<(), String> {
    for (what, d) in [("current", &r.attuale), ("new", &r.nuovo)] {
        if !(1..=247).contains(&d.unit_id) {
            return Err(format!("{what} address {} is not 1-247", d.unit_id));
        }
    }
    r.attuale.seriale.check("current serial")?;
    if r.scritture.is_empty() {
        return Err("the recipe writes nothing".into());
    }
    let steps = r.scritture.len() + r.salva.len() + usize::from(r.identita.is_some());
    if steps > MAX_STEPS {
        return Err(format!("{steps} steps (at most {MAX_STEPS})"));
    }
    for p in r.scritture.iter().chain(&r.salva) {
        if registro(p.valore).is_none() {
            return Err(format!("value {} of «{}» is not 0-65535", p.valore, p.nome));
        }
    }
    if let Some(i) = &r.identita {
        if !matches!(i.area, AreaModbus::Holding | AreaModbus::Input) {
            return Err(format!(
                "identity «{}»: not a holding or input register",
                i.nome
            ));
        }
        if i.valore.is_some_and(|v| registro(v).is_none()) {
            return Err(format!("identity «{}»: value is not 0-65535", i.nome));
        }
    }
    // The writes after the first one go to the current address: a module that
    // takes the new address at once would not get them.
    if r.effetto.as_deref() == Some("subito") {
        return Err("a module that takes the new values at once is not supported".into());
    }
    Ok(())
}

/// Another device of the bus that answers where the module answers now:
/// same address (the caller checks the serial). The device being
/// commissioned is skipped: the entry with its name. Only when the request
/// names no device, in the mode «attuali», one entry at that address is
/// skipped (there the running project has the module at that address by
/// definition). A named device that is not at that address skips nothing:
/// the entry there is another device (a draft address not saved yet).
pub fn conflitto(devices: &[(u8, String)], r: &Ricetta, me: Option<&str>) -> Option<(u8, String)> {
    let at: Vec<&(u8, String)> = devices
        .iter()
        .filter(|(u, _)| *u == r.attuale.unit_id)
        .collect();
    let me = match me.filter(|n| !n.trim().is_empty()) {
        Some(n) => at.iter().position(|(_, nome)| nome == n),
        None => (r.modo == MODO_ATTUALI).then_some(0),
    };
    at.iter()
        .enumerate()
        .find(|(i, _)| Some(*i) != me)
        .map(|(_, d)| (*d).clone())
}

/// One step to do.
enum Op {
    Read {
        area: AreaModbus,
        expected: Option<i64>,
    },
    Write {
        value: i64,
    },
}

/// The steps of the recipe, in order.
fn plan(r: &Ricetta) -> Vec<(Passo, String, u16, Op)> {
    let mut out = Vec::new();
    if let Some(i) = &r.identita {
        out.push((
            Passo::Identity,
            i.nome.clone(),
            i.indirizzo,
            Op::Read {
                area: i.area,
                expected: i.valore,
            },
        ));
    }
    for (step, list) in [(Passo::Write, &r.scritture), (Passo::Save, &r.salva)] {
        for p in list {
            out.push((
                step,
                p.nome.clone(),
                p.indirizzo_scrittura.unwrap_or(p.indirizzo),
                Op::Write { value: p.valore },
            ));
        }
    }
    out
}

/// Runs the recipe on `dev`: the identity read, then one FC06 per write, in
/// order, to the current address. The first step that does not succeed stops
/// the sequence; the steps after it are «not done». Gives back the outcome of
/// each step, and the transport fault if the connection is gone (a running
/// session must then reconnect).
pub async fn esegui<D: Dispositivo>(
    dev: &mut D,
    r: &Ricetta,
    timeout: Duration,
    source: &str,
) -> (Vec<EsitoPasso>, Option<anyhow::Error>) {
    esegui_finche(dev, r, timeout, source, || false).await
}

/// [`esegui`], that stops before the next step when `given_up` says the
/// request no longer waits (its time ran out, or the IDE went away). Nobody
/// would see the outcome, and a save sent after that is a write the user was
/// told did not happen. The steps not sent say «not done».
pub async fn esegui_finche<D: Dispositivo>(
    dev: &mut D,
    r: &Ricetta,
    timeout: Duration,
    source: &str,
    given_up: impl Fn() -> bool,
) -> (Vec<EsitoPasso>, Option<anyhow::Error>) {
    let unit_id = r.attuale.unit_id;
    dev.imposta_unita(unit_id);
    let plan = plan(r);
    let mut steps: Vec<EsitoPasso> = plan
        .iter()
        .map(|(step, nome, indirizzo, _)| EsitoPasso {
            step: *step,
            nome: nome.clone(),
            indirizzo: *indirizzo,
            outcome: EsitoOp::NotDone,
        })
        .collect();
    let mut fault = None;
    let no_answer = || EsitoOp::NoAnswer;
    for (i, (step, nome, indirizzo, op)) in plan.iter().enumerate() {
        if given_up() {
            warn!(source = %source, unit_id, step = ?step, register = indirizzo, parameter = %nome,
                "Modbus: commissioning given up by the IDE, the sequence stops");
            break;
        }
        let outcome = match op {
            Op::Read { area, expected } => {
                match tokio::time::timeout(timeout, dev.leggi(*area, *indirizzo, 1)).await {
                    Err(_) => no_answer(),
                    Ok(Err(e)) if e_trasporto(&e) => {
                        let error = e.to_string();
                        fault = Some(anyhow::Error::from(e));
                        EsitoOp::ConnectionLost { error }
                    }
                    Ok(Err(e)) => EsitoOp::Refused {
                        error: e.to_string(),
                    },
                    Ok(Ok(Letti::Registri(v))) => {
                        match (v.first().copied(), expected.and_then(registro)) {
                            (None, _) => EsitoOp::Refused {
                                error: "risposta vuota".into(),
                            },
                            (Some(value), Some(expected)) if value != expected => {
                                EsitoOp::Mismatch { expected, value }
                            }
                            (Some(value), _) => EsitoOp::Done { value },
                        }
                    }
                    Ok(Ok(Letti::Bit(_))) => EsitoOp::Refused {
                        error: "non è un registro".into(),
                    },
                }
            }
            Op::Write { value } => match registro(*value) {
                None => EsitoOp::Refused {
                    error: format!("valore {value} fuori da un registro"),
                },
                // One register: FC06, never FC16.
                Some(v) => {
                    match tokio::time::timeout(timeout, dev.scrivi_registri(*indirizzo, &[v])).await
                    {
                        Err(_) => no_answer(),
                        Ok(Err(e)) if e_trasporto(&e) => {
                            let error = e.to_string();
                            fault = Some(anyhow::Error::from(e));
                            EsitoOp::ConnectionLost { error }
                        }
                        Ok(Err(e)) => EsitoOp::Refused {
                            error: e.to_string(),
                        },
                        Ok(Ok(())) => EsitoOp::Done { value: v },
                    }
                }
            },
        };
        let done = matches!(outcome, EsitoOp::Done { .. });
        if done {
            info!(source = %source, unit_id, step = ?step, register = indirizzo, parameter = %nome,
                outcome = ?outcome, "Modbus: commissioning step done");
        } else {
            warn!(source = %source, unit_id, step = ?step, register = indirizzo, parameter = %nome,
                outcome = ?outcome, "Modbus: commissioning step failed, the sequence stops");
        }
        steps[i].outcome = outcome;
        if !done {
            break;
        }
    }
    if completed(&steps) {
        info!(source = %source, unit_id, new_unit_id = r.nuovo.unit_id, steps = steps.len(),
            effect = r.effetto.as_deref().unwrap_or("?"), "Modbus: commissioning written and saved");
    }
    (steps, fault)
}

/// How long the commissioning may take: one answer per step, plus a round of
/// the bus in progress.
fn wait_for(r: &Ricetta, timeout: Duration) -> Duration {
    let steps = (r.scritture.len() + r.salva.len() + 1) as u32 + 2;
    timeout
        .saturating_mul(steps)
        .clamp(Duration::from_secs(3), Duration::from_secs(60))
}

fn ops_job(
    ricetta: Ricetta,
    timeout: Duration,
) -> (Job, oneshot::Receiver<anyhow::Result<Vec<EsitoPasso>>>) {
    let (reply, answer) = oneshot::channel();
    (
        Job::Ops {
            ricetta,
            timeout,
            reply,
        },
        answer,
    )
}

/// The commissioning of a module on the serial bus `cfg` (the draft of the
/// IDE: its port, and its serial and devices when no bus runs there).
pub async fn commission_rtu(
    cfg: &ModbusRtuConfig,
    req: Commission,
) -> Result<Vec<EsitoPasso>, Errore> {
    let refuse = |r| Err(Errore::Rifiuto(r));
    if let Err(e) = check(&req.ricetta) {
        return refuse(Rifiuto::Invalid(e));
    }
    let timeout = Duration::from_millis(req.timeout_ms.clamp(50, MAX_TIMEOUT_MS));
    let wait = wait_for(&req.ricetta, timeout);
    let me = req.dispositivo.as_deref();
    let attuale = req.ricetta.attuale.clone();
    let conflict = |line: &LineaRtu| -> Option<Rifiuto> {
        if !line.seriale.same(&attuale.seriale) {
            return None;
        }
        conflitto(&line.devices, &req.ricetta, me)
            .map(|(unit_id, nome)| Rifiuto::AddressConflict { nome, unit_id })
    };
    let endpoint = test_read::endpoint_rtu(cfg);
    let draft = LineaRtu::of(cfg);
    if let Some((tx, line)) = test_read::running_line(&cfg.id, &endpoint) {
        let line = line.unwrap_or_else(|| draft.clone());
        if !line.seriale.same(&attuale.seriale) {
            // The devices of the bus do not understand frames at another
            // serial; a device of the draft at the serial of the recipe does.
            if let Some(r) = conflict(&draft) {
                return refuse(r);
            }
            return with_the_port_lent(cfg, &tx, req.ricetta, timeout, wait).await;
        }
        // The devices of the running bus, and those of the draft: a device
        // added in the draft and not deployed yet can be wired already, and
        // it talks at the serial of the bus that runs.
        let found = conflitto(&line.devices, &req.ricetta, me)
            .or_else(|| conflitto(&draft.devices, &req.ricetta, me));
        if let Some((unit_id, nome)) = found {
            return refuse(Rifiuto::AddressConflict { nome, unit_id });
        }
        return test_read::through(&tx, wait, ops_job(req.ricetta, timeout))
            .await
            .map_err(Errore::Guasto);
    }
    // No bus on the port: a connection of its own, at the serial of the
    // recipe. The devices are those of the draft.
    if let Some(r) = conflict(&draft) {
        return refuse(r);
    }
    on_a_port_of_its_own(cfg, req.ricetta, timeout, wait).await
}

/// The recipe on a temporary connection with its serial: the port is opened
/// with the buffers cleared, and closed after the last step.
async fn on_a_port_of_its_own(
    cfg: &ModbusRtuConfig,
    ricetta: Ricetta,
    timeout: Duration,
    wait: Duration,
) -> Result<Vec<EsitoPasso>, Errore> {
    let mut temp = cfg.clone();
    ricetta.attuale.seriale.apply(&mut temp);
    let unit_id = ricetta.attuale.unit_id;
    test_read::on_its_own(wait, ops_job(ricetta, timeout), |job| {
        test_read::temporary_rtu(&temp, unit_id, job)
    })
    .await
    .map_err(|e| match e.downcast_ref::<PortBusy>() {
        Some(b) => Errore::Rifiuto(Rifiuto::PortBusy {
            device: b.device.clone(),
        }),
        None => Errore::Guasto(e),
    })
}

/// The recipe at another serial than the running bus `tx` (phase 5): the bus
/// lends its port, the recipe runs on a port of its own, and the bus takes
/// the port back at the end, also when the request is dropped halfway (the
/// [`crate::prestito::Prestito`] goes back on drop).
async fn with_the_port_lent(
    cfg: &ModbusRtuConfig,
    tx: &tokio::sync::mpsc::Sender<Job>,
    ricetta: Ricetta,
    timeout: Duration,
    wait: Duration,
) -> Result<Vec<EsitoPasso>, Errore> {
    let prestito = crate::prestito::borrow(tx, LEND_WAIT)
        .await
        .map_err(Errore::Guasto)?;
    info!(source = %cfg.id, device = %cfg.device, baud = ricetta.attuale.seriale.baud_rate,
        "Modbus: commissioning on the lent port");
    let r = on_a_port_of_its_own(cfg, ricetta, timeout, wait).await;
    prestito.resume();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seriale(baud: u32) -> Seriale {
        Seriale {
            baud_rate: baud,
            parity: "N".into(),
            data_bits: 8,
            stop_bits: 1,
        }
    }

    fn p(nome: &str, indirizzo: u16, valore: i64) -> ParametroSetup {
        ParametroSetup {
            nome: nome.into(),
            indirizzo,
            valore,
            indirizzo_scrittura: None,
        }
    }

    /// The recipe of the 2000.35.021 in setup (dip 1-0: address 1, 9600),
    /// to address 5 at 9600 N.
    pub(crate) fn ricetta_2000_35_021(modo: &str, attuale: u8, nuovo: u8) -> Ricetta {
        Ricetta {
            modo: modo.into(),
            attuale: Dove {
                unit_id: attuale,
                seriale: seriale(9600),
            },
            identita: Some(Identita {
                nome: "id_macchina".into(),
                indirizzo: 0,
                area: AreaModbus::Holding,
                valore: Some(7),
            }),
            scritture: vec![
                p("indirizzo_modbus", 2, nuovo as i64),
                p("baudrate", 4, 3),
                p("parita", 5, 0),
            ],
            salva: vec![p("comando", 251, 49600)],
            effetto: Some("riaccensione".into()),
            nuovo: Dove {
                unit_id: nuovo,
                seriale: seriale(9600),
            },
        }
    }

    #[test]
    fn the_recipe_of_the_ide_deserializes() {
        let r: Commission = serde_json::from_value(serde_json::json!({
            "dispositivo": "analizzatore",
            "timeout_ms": 500,
            "ricetta": {
                "modo": "dip_1_0",
                "attuale": {"unit_id": 1, "seriale": {"baud_rate": 9600, "parity": "N", "data_bits": 8, "stop_bits": 1}},
                "seriale_del_bus": true,
                "identita": {"nome": "id_macchina", "indirizzo": 0, "area": "holding", "valore": 7},
                "scritture": [{"nome": "indirizzo_modbus", "indirizzo": 2, "valore": 5}],
                "salva": [{"nome": "comando", "indirizzo": 251, "valore": 49600}],
                "effetto": "riaccensione",
                "nuovo": {"unit_id": 5, "seriale": {"baud_rate": 9600, "parity": "N", "data_bits": 8, "stop_bits": 1}},
            },
        }))
        .unwrap();
        assert_eq!(r.ricetta.identita.unwrap().valore, Some(7));
        assert_eq!(r.ricetta.salva[0].valore, 49600);
        assert!(check(&ricetta_2000_35_021("dip_1_0", 1, 5)).is_ok());
    }

    #[test]
    fn a_bad_recipe_is_refused_before_the_wire() {
        let ok = || ricetta_2000_35_021("dip_1_0", 1, 5);
        let mut r = ok();
        r.nuovo.unit_id = 0;
        assert!(check(&r).unwrap_err().contains("new address"));
        let mut r = ok();
        r.attuale.unit_id = 248;
        assert!(check(&r).is_err());
        let mut r = ok();
        r.scritture[1].valore = 70_000;
        assert!(check(&r).unwrap_err().contains("70000"));
        let mut r = ok();
        r.salva[0].valore = -1;
        assert!(check(&r).is_err());
        let mut r = ok();
        r.scritture.clear();
        assert!(check(&r).is_err());
        let mut r = ok();
        r.attuale.seriale.parity = "X".into();
        assert!(check(&r).is_err());
        let mut r = ok();
        r.effetto = Some("subito".into());
        assert!(check(&r).is_err());
        let mut r = ok();
        r.identita.as_mut().unwrap().area = AreaModbus::Coil;
        assert!(check(&r).is_err());
    }

    #[test]
    fn the_device_itself_is_not_a_conflict() {
        let devices = vec![
            (1, "analizzatore".to_string()),
            (3, "contatore".to_string()),
        ];
        // Dip mode at 1, another device at 1: a conflict.
        let r = ricetta_2000_35_021("dip_1_0", 1, 5);
        assert_eq!(
            conflitto(&devices, &r, Some("nuovo")),
            Some((1, "analizzatore".into()))
        );
        // The device at 1 is the module itself, by its name.
        assert_eq!(conflitto(&devices, &r, Some("analizzatore")), None);
        // «attuali»: the running project has the module there.
        let r = ricetta_2000_35_021(MODO_ATTUALI, 1, 5);
        assert_eq!(conflitto(&devices, &r, None), None);
        // Two devices at the current address: one is not the module.
        let two = vec![(1, "a".to_string()), (1, "b".to_string())];
        assert_eq!(conflitto(&two, &r, Some("b")), Some((1, "a".into())));
        assert_eq!(conflitto(&two, &r, None), Some((1, "b".into())));
        // Nobody at the current address.
        let r = ricetta_2000_35_021("dip_1_0", 7, 5);
        assert_eq!(conflitto(&devices, &r, None), None);
        // «attuali» with a named device that is not at that address (its
        // draft address is not saved yet): the entry there is another
        // device, and it is not skipped.
        let r = ricetta_2000_35_021(MODO_ATTUALI, 3, 5);
        assert_eq!(
            conflitto(&devices, &r, Some("nuovo")),
            Some((3, "contatore".into()))
        );
        assert_eq!(conflitto(&devices, &r, Some("contatore")), None);
    }

    /// The serial compares as the port opens it: an empty parity is N.
    #[test]
    fn the_serial_compares_as_the_port_opens() {
        let mut bus = seriale(9600);
        bus.parity = String::new();
        assert!(bus.same(&seriale(9600)));
        let mut e = seriale(9600);
        e.parity = "e".into();
        assert!(!bus.same(&e));
        let mut e2 = seriale(9600);
        e2.parity = "E".into();
        assert!(e.same(&e2));
        assert!(!bus.same(&seriale(19200)));
        let mut due = seriale(9600);
        due.stop_bits = 2;
        assert!(!bus.same(&due));
        // A serial without the optional fields takes N, 8, 1.
        let corta: Seriale =
            serde_json::from_value(serde_json::json!({"baud_rate": 9600})).unwrap();
        assert_eq!(corta, seriale(9600));
    }

    /// A running bus at the same serial, and a device of the draft (not
    /// deployed yet) at the current address: refused, nothing goes into the
    /// session.
    #[tokio::test]
    async fn a_draft_device_on_a_running_bus_is_a_conflict_too() {
        let running: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_draft_running", "device": "/dev/sws-test-draft-running", "baud_rate": 9600,
            "devices": [{"unit_id": 5, "nome": "analizzatore"}],
        }))
        .unwrap();
        let registration = test_read::register_rtu(&running);
        let draft: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_draft_running", "device": "/dev/sws-test-draft-running", "baud_rate": 9600,
            "devices": [{"unit_id": 5, "nome": "analizzatore"}, {"unit_id": 1, "nome": "nuovo_contatore"}],
        }))
        .unwrap();
        let e = commission_rtu(
            &draft,
            Commission {
                ricetta: ricetta_2000_35_021("dip_1_0", 1, 5),
                dispositivo: Some("analizzatore".into()),
                timeout_ms: 100,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&e, Errore::Rifiuto(Rifiuto::AddressConflict { nome, unit_id: 1 }) if nome == "nuovo_contatore"),
            "{e:?}"
        );
        assert!(registration.rx.lock().await.try_recv().is_err());
    }

    #[test]
    fn the_outcome_is_the_json_the_ide_reads() {
        let s = EsitoPasso {
            step: Passo::Save,
            nome: "comando".into(),
            indirizzo: 251,
            outcome: EsitoOp::Done { value: 49600 },
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::json!({"step": "save", "nome": "comando", "indirizzo": 251, "outcome": "done", "value": 49600})
        );
        let m = EsitoOp::Mismatch {
            expected: 7,
            value: 8,
        };
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            serde_json::json!({"outcome": "mismatch", "expected": 7, "value": 8})
        );
        assert_eq!(
            serde_json::to_value(EsitoOp::NotDone).unwrap(),
            serde_json::json!({"outcome": "not_done"})
        );
    }

    #[test]
    fn the_wait_grows_with_the_steps() {
        let r = ricetta_2000_35_021("dip_1_0", 1, 5);
        // 3 writes + 1 save + identity + 2 = 7 answers.
        assert_eq!(
            wait_for(&r, Duration::from_millis(1000)),
            Duration::from_secs(7)
        );
        assert_eq!(
            wait_for(&r, Duration::from_millis(100)),
            Duration::from_secs(3)
        );
        assert_eq!(
            wait_for(&r, Duration::from_millis(MAX_TIMEOUT_MS)),
            Duration::from_secs(60)
        );
    }

    /// A bus runs on the port at 9600, a recipe at 38400 (dip 1-1): the bus
    /// is asked for its port, and nothing else goes into the session. A bus
    /// that does not lend (here the job is dropped) gives a clear error.
    #[tokio::test]
    async fn another_serial_on_a_running_bus_asks_for_the_port() {
        let cfg: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_lending", "device": "/dev/sws-test-lending", "baud_rate": 9600,
        }))
        .unwrap();
        let registration = test_read::register_rtu(&cfg);
        let mut r = ricetta_2000_35_021("dip_1_1", 1, 5);
        r.attuale.seriale.baud_rate = 38400;
        let bus = async {
            let job = registration.rx.lock().await.recv().await.unwrap();
            assert!(matches!(job, Job::Lend(_)), "the port is asked for");
        };
        let (e, ()) = tokio::join!(
            commission_rtu(
                &cfg,
                Commission {
                    ricetta: r,
                    dispositivo: None,
                    timeout_ms: 100,
                },
            ),
            bus
        );
        let e = e.unwrap_err();
        assert!(
            matches!(&e, Errore::Guasto(g) if g.to_string().contains("non ha prestato")),
            "{e:?}"
        );
        assert!(registration.rx.lock().await.try_recv().is_err());
    }

    /// At another serial than the running bus, a device of the draft at the
    /// serial of the recipe and at the current address is a conflict: the
    /// port is not even asked for.
    #[tokio::test]
    async fn a_draft_device_at_the_recipe_serial_is_a_conflict_on_a_lent_port() {
        let running: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_lending_conflict", "device": "/dev/sws-test-lending-conflict", "baud_rate": 9600,
        }))
        .unwrap();
        let registration = test_read::register_rtu(&running);
        let draft: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_lending_conflict", "device": "/dev/sws-test-lending-conflict", "baud_rate": 38400,
            "devices": [{"unit_id": 1, "nome": "contatore"}],
        }))
        .unwrap();
        let mut r = ricetta_2000_35_021("dip_1_1", 1, 5);
        r.attuale.seriale.baud_rate = 38400;
        let e = commission_rtu(
            &draft,
            Commission {
                ricetta: r,
                dispositivo: Some("analizzatore".into()),
                timeout_ms: 100,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(
                &e,
                Errore::Rifiuto(Rifiuto::AddressConflict { unit_id: 1, .. })
            ),
            "{e:?}"
        );
        assert!(registration.rx.lock().await.try_recv().is_err());
    }

    /// A running bus with another device at the current address and at the
    /// same serial: refused, nothing goes into the session.
    #[tokio::test]
    async fn another_device_at_the_current_address_is_refused() {
        let cfg: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_conflict", "device": "/dev/sws-test-conflict", "baud_rate": 9600,
            "devices": [{"unit_id": 1, "nome": "contatore"}, {"unit_id": 5, "nome": "analizzatore"}],
        }))
        .unwrap();
        let registration = test_read::register_rtu(&cfg);
        let e = commission_rtu(
            &cfg,
            Commission {
                ricetta: ricetta_2000_35_021("dip_1_0", 1, 5),
                dispositivo: Some("analizzatore".into()),
                timeout_ms: 100,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(&e, Errore::Rifiuto(Rifiuto::AddressConflict { nome, unit_id: 1 }) if nome == "contatore"),
            "{e:?}"
        );
        assert!(registration.rx.lock().await.try_recv().is_err());
    }

    /// No bus on the port: the draft devices count, at the draft serial.
    #[tokio::test]
    async fn without_a_bus_the_draft_devices_count() {
        let cfg: ModbusRtuConfig = serde_json::from_value(serde_json::json!({
            "id": "bus_draft", "device": "/dev/sws-test-draft-conflict", "baud_rate": 9600,
            "devices": [{"unit_id": 1, "nome": "contatore"}],
        }))
        .unwrap();
        let req = |baud| {
            let mut r = ricetta_2000_35_021("dip_1_0", 1, 5);
            r.attuale.seriale.baud_rate = baud;
            Commission {
                ricetta: r,
                dispositivo: None,
                timeout_ms: 100,
            }
        };
        let e = commission_rtu(&cfg, req(9600)).await.unwrap_err();
        assert!(
            matches!(&e, Errore::Rifiuto(Rifiuto::AddressConflict { .. })),
            "{e:?}"
        );
        // At 38400 the other device does not understand the frames: the
        // temporary connection is tried (and the port does not exist here).
        let e = commission_rtu(&cfg, req(38400)).await.unwrap_err();
        assert!(
            matches!(&e, Errore::Guasto(g) if g.to_string().contains("/dev/sws-test-draft-conflict")),
            "{e:?}"
        );
    }

    #[test]
    fn a_port_held_by_another_program_says_so() {
        let busy = test_read::open_error(
            "/dev/ttyCOM2",
            tokio_serial::Error::new(tokio_serial::ErrorKind::NoDevice, "Device or resource busy"),
        );
        assert_eq!(
            busy.downcast_ref::<PortBusy>(),
            Some(&PortBusy {
                device: "/dev/ttyCOM2".into()
            })
        );
        assert!(busy.to_string().contains("occupata"));
        let missing = test_read::open_error(
            "/dev/ttyCOM9",
            tokio_serial::Error::new(
                tokio_serial::ErrorKind::Io(std::io::ErrorKind::NotFound),
                "No such file",
            ),
        );
        assert!(missing.downcast_ref::<PortBusy>().is_none());
        assert!(missing.to_string().contains("/dev/ttyCOM9"));
    }
}
