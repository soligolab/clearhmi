//! The energy of the plant (05-12-2026, plan `docs/plans/2026-11-01-gestione-energia.md`,
//! phase 1).
//!
//! The maintainer: «un componente globale in cui inserisco tutti i generatori,
//! utilizzatori e moduli bidirezionali […] una visibilità sui consumi di casa
//! divisi per utilizzatori». The decisions: roles (grid, production, storage)
//! and a tree of consumers; the cumulative counter when there is one, else the
//! power integrated in time; the minute for `minute_days`, then the hour.
//!
//! How:
//! - every measured thing is an [`Element`] with an accumulator: a counter
//!   gives the difference (a smaller value = the counter started again); a
//!   power is integrated with the value held since the last sample, at each
//!   update and at a beat of [`BEAT`], and stops past `max_gap_s` or with a Bad
//!   quality (the hole is not invented: the covered seconds say it);
//! - at each new minute the rows go to `energy.db` ([`store`]), with the house
//!   computed from the roles when no tag measures it;
//! - the totals of the periods (today, yesterday, month, last month, year)
//!   become read-only tags `energy.<id>.*`: tiles, texts, alarms, scripts and
//!   LVGL use them with nothing new;
//! - once a day the minutes older than `minute_days` become hours.
//!
//! Not on an IDE instance: there the project is the design; the energy lives
//! on the device.

pub mod api;
pub mod calendar;
pub mod store;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use hmi_core::project::{EnergyConfig, TypeDef};
use hmi_core::{TagDb, TagDef, TagQuality, TagState, TagValue};
use tokio::sync::{broadcast, Mutex};
use tokio_util::sync::CancellationToken;

use calendar::Grain;
use store::Row;

/// The beat of the integration and of the power tags.
pub const BEAT: Duration = Duration::from_secs(10);

/// The id of the house, as an element and as a node.
pub const HOUSE: &str = "house";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Grid,
    Production,
    Storage,
    Consumer,
    House,
}

/// A thing that is measured.
#[derive(Debug, Clone)]
pub struct Element {
    pub id: String,
    pub role: Role,
    pub power_tag: Option<String>,
    pub counter_in: Option<String>,
    pub counter_out: Option<String>,
    /// From the unit of the power tag to kW (W → 0.001).
    pub power_to_kw: f64,
    /// From the unit of the counters to kWh (Wh → 0.001).
    pub counter_to_kwh: f64,
}

/// The unit of a tag or of a leaf of an instance (`plug.tv.power`): the `unit`
/// of the tag, or of the member the path reaches through the types.
pub fn unit_of(id: &str, tags: &[TagDef], types: &[TypeDef]) -> Option<String> {
    if let Some(t) = tags.iter().find(|t| t.id == id) {
        return t.unit.clone();
    }
    let root = tags
        .iter()
        .filter(|t| t.type_ref.is_some() && id.starts_with(&format!("{}.", t.id)))
        .max_by_key(|t| t.id.len())?;
    let mut ty = root.type_ref.clone()?;
    let rest = &id[root.id.len() + 1..];
    let parts: Vec<&str> = rest
        .split('.')
        .map(|p| p.split('[').next().unwrap_or(p))
        .collect();
    for (i, name) in parts.iter().enumerate() {
        let td = types.iter().find(|t| t.id == ty)?;
        let m = td.members.iter().find(|m| m.name == *name)?;
        if i + 1 == parts.len() {
            return m.unit.clone();
        }
        ty = m.type_ref.clone()?;
    }
    None
}

/// The factor that turns a power in `unit` into kW. The unit comes from the
/// list of units (`hmi_core::units`): «mW» is not «MW». Without a known power
/// unit the power is in W, as before.
fn power_factor(unit: Option<&str>) -> f64 {
    unit.and_then(|u| hmi_core::units::factor_to(u, "W"))
        .map(|f| f / 1000.0)
        .unwrap_or(0.001)
}

/// The factor that turns a counter in `unit` into kWh. Without a known energy
/// unit the counter is in kWh, as before.
fn counter_factor(unit: Option<&str>) -> f64 {
    unit.and_then(|u| hmi_core::units::factor_to(u, "Wh"))
        .map(|f| f / 1000.0)
        .unwrap_or(1.0)
}

/// The elements of a configuration, with the units of their tags.
pub fn elements(cfg: &EnergyConfig, tags: &[TagDef], types: &[TypeDef]) -> Vec<Element> {
    let el = |id: &str,
              role: Role,
              power: Option<&String>,
              cin: Option<&String>,
              cout: Option<&String>| Element {
        id: id.to_string(),
        role,
        power_tag: power.cloned(),
        counter_in: cin.cloned(),
        counter_out: cout.cloned(),
        power_to_kw: power_factor(power.and_then(|p| unit_of(p, tags, types)).as_deref()),
        counter_to_kwh: counter_factor(
            cin.or(cout)
                .and_then(|c| unit_of(c, tags, types))
                .as_deref(),
        ),
    };
    let mut out = Vec::new();
    if let Some(g) = &cfg.grid {
        out.push(el(
            &g.id,
            Role::Grid,
            g.power_tag.as_ref(),
            g.counter_in.as_ref(),
            g.counter_out.as_ref(),
        ));
    }
    for m in &cfg.production {
        out.push(el(
            &m.id,
            Role::Production,
            m.power_tag.as_ref(),
            m.counter_in.as_ref(),
            m.counter_out.as_ref(),
        ));
    }
    for m in &cfg.storage {
        out.push(el(
            &m.id,
            Role::Storage,
            m.power_tag.as_ref(),
            m.counter_in.as_ref(),
            m.counter_out.as_ref(),
        ));
    }
    if let Some(h) = &cfg.house_power_tag {
        out.push(el(HOUSE, Role::House, Some(h), None, None));
    }
    for (n, _) in cfg.consumer_nodes() {
        if n.power_tag.is_some() || n.counter_tag.is_some() {
            out.push(el(
                &n.id,
                Role::Consumer,
                n.power_tag.as_ref(),
                n.counter_tag.as_ref(),
                None,
            ));
        }
    }
    out
}

/// What a tag is to an element.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Use {
    Power,
    CounterIn,
    CounterOut,
}

/// The accumulator of an element for the minute in progress.
#[derive(Debug, Default)]
struct Acc {
    row: Row,
    /// The power held since the last sample (kW) and when it came.
    held: Option<(f64, i64)>,
    /// Up to when the power is integrated.
    integrated_to: Option<i64>,
    last_in: Option<f64>,
    last_out: Option<f64>,
    /// A fall of a counter in the last minutes: the old maximum and when.
    dip_in: Dip,
    dip_out: Dip,
    /// When a counter last gave a value.
    counter_seen: Option<i64>,
}

fn number(v: &TagValue) -> Option<f64> {
    match v {
        TagValue::Float(f) if f.is_finite() => Some(*f),
        TagValue::Int(i) => Some(*i as f64),
        TagValue::Bool(b) => Some(*b as u8 as f64),
        _ => None,
    }
}

/// How long a counter that went down is held suspect (ms).
const DIP_WINDOW_MS: i64 = 15 * 60_000;

/// A counter that went down, with the highest value it had before.
type Dip = Option<(f64, i64)>;

/// A counter: the difference from the last value.
///
/// A smaller value is a counter that started again from zero, and its value is
/// counted. But a source that reads zero for a moment and then gives the true
/// value again looks the same, and the return would count the whole counter as
/// energy of one minute. So after a fall the counter is held suspect for
/// [`DIP_WINDOW_MS`]: growth below the old maximum counts nothing, and a return
/// above it counts only what is above it.
fn counter_delta(last: Option<f64>, dip: &mut Dip, now: f64, at: i64) -> f64 {
    let Some(l) = last else { return 0.0 };
    if let Some((high, since)) = *dip {
        if at - since <= DIP_WINDOW_MS {
            if now >= high {
                *dip = None;
                return now - high;
            }
            return 0.0;
        }
        *dip = None;
    }
    if now >= l {
        now - l
    } else {
        *dip = Some((l, at));
        now
    }
}

/// The engine of the open project.
struct Engine {
    elements: Vec<Element>,
    accs: Vec<Acc>,
    by_tag: HashMap<String, Vec<(usize, Use)>>,
    max_gap_ms: i64,
    minute_start: i64,
}

impl Engine {
    fn new(elements: Vec<Element>, max_gap_s: u32, now: i64) -> Self {
        let mut by_tag: HashMap<String, Vec<(usize, Use)>> = HashMap::new();
        for (i, e) in elements.iter().enumerate() {
            for (t, u) in [
                (&e.power_tag, Use::Power),
                (&e.counter_in, Use::CounterIn),
                (&e.counter_out, Use::CounterOut),
            ] {
                if let Some(t) = t {
                    by_tag.entry(t.clone()).or_default().push((i, u));
                }
            }
        }
        let accs = elements.iter().map(|_| Acc::default()).collect();
        Self {
            elements,
            accs,
            by_tag,
            max_gap_ms: max_gap_s as i64 * 1000,
            minute_start: now - now.rem_euclid(60_000),
        }
    }

    /// The power of `i` integrated up to `to`.
    fn integrate(&mut self, i: usize, to: i64) {
        let e = &self.elements[i];
        let a = &mut self.accs[i];
        let from = a.integrated_to.unwrap_or(to);
        a.integrated_to = Some(to);
        let Some((p, seen)) = a.held else { return };
        if to <= from || to - seen > self.max_gap_ms {
            return;
        }
        let dt = (to - from) as f64;
        let kwh = p * dt / 3_600_000.0;
        if kwh >= 0.0 && e.counter_in.is_none() {
            a.row.kwh_in += kwh;
        } else if kwh < 0.0 && e.counter_out.is_none() {
            a.row.kwh_out += -kwh;
        }
        if e.counter_in.is_none() || e.counter_out.is_none() {
            a.row.covered_s += dt / 1000.0;
        }
    }

    /// A value of a tag.
    fn value(&mut self, tag: &str, state: &TagState, now: i64) {
        let Some(uses) = self.by_tag.get(tag).cloned() else {
            return;
        };
        let v = number(&state.value)
            .filter(|_| state.quality != TagQuality::Bad && state.timestamp_ms != 0);
        for (i, u) in uses {
            match u {
                Use::Power => {
                    self.integrate(i, now);
                    let k = self.elements[i].power_to_kw;
                    self.accs[i].held = v.map(|v| (v * k, now));
                }
                Use::CounterIn | Use::CounterOut => {
                    let Some(v) = v else { continue };
                    let kwh = v * self.elements[i].counter_to_kwh;
                    let a = &mut self.accs[i];
                    if u == Use::CounterIn {
                        a.row.kwh_in += counter_delta(a.last_in, &mut a.dip_in, kwh, now);
                        a.last_in = Some(kwh);
                    } else {
                        a.row.kwh_out += counter_delta(a.last_out, &mut a.dip_out, kwh, now);
                        a.last_out = Some(kwh);
                    }
                    a.counter_seen = Some(now);
                }
            }
        }
    }

    /// The rows of the minute that ends at `end`, the house computed from the
    /// roles when no tag measures it; the accumulators start again.
    fn close_minute(&mut self, end: i64) -> Vec<(String, Row)> {
        for i in 0..self.elements.len() {
            self.integrate(i, end);
        }
        let mut rows = Vec::new();
        let (mut house, mut house_seen) = (0.0, false);
        let measured_house = self.elements.iter().any(|e| e.role == Role::House);
        for (e, a) in self.elements.iter().zip(self.accs.iter_mut()) {
            let mut row = std::mem::take(&mut a.row);
            if (e.counter_in.is_some() || e.counter_out.is_some())
                && a.counter_seen.is_some_and(|s| end - s <= self.max_gap_ms)
            {
                row.covered_s = 60.0;
            }
            row.covered_s = row.covered_s.min(60.0);
            match e.role {
                Role::Grid | Role::Storage => {
                    let sign = if e.role == Role::Grid { 1.0 } else { -1.0 };
                    house += sign * (row.kwh_in - row.kwh_out);
                    house_seen |= row.covered_s > 0.0;
                }
                Role::Production => {
                    house += row.kwh_in;
                    house_seen |= row.covered_s > 0.0;
                }
                _ => {}
            }
            if row.covered_s > 0.0 || row.kwh_in != 0.0 || row.kwh_out != 0.0 {
                rows.push((e.id.clone(), row));
            }
        }
        if !measured_house && house_seen {
            rows.push((
                HOUSE.to_string(),
                Row {
                    kwh_in: house.max(0.0),
                    kwh_out: 0.0,
                    covered_s: 60.0,
                },
            ));
        }
        rows
    }

    /// The last values of the counters, to save.
    ///
    /// A counter that went down in the last minutes is saved with its old
    /// maximum, not with the low value: when the runtime stops, the sources
    /// stop and the counters read zero, and the next start would take the true
    /// value as a growth from zero (the whole counter in one minute, 06-12-2026).
    fn counters(&self) -> Vec<(String, &'static str, f64)> {
        let mut out = Vec::new();
        for (e, a) in self.elements.iter().zip(&self.accs) {
            if let Some(v) = a.dip_in.map(|(high, _)| high).or(a.last_in) {
                out.push((e.id.clone(), "in", v));
            }
            if let Some(v) = a.dip_out.map(|(high, _)| high).or(a.last_out) {
                out.push((e.id.clone(), "out", v));
            }
        }
        out
    }

    /// The power of each element now, in W.
    fn power_w(&self, i: usize, now: i64) -> Option<f64> {
        self.accs[i]
            .held
            .filter(|(_, seen)| now - seen <= self.max_gap_ms)
            .map(|(p, _)| p * 1000.0)
    }
}

// ── The totals and the tags ──────────────────────────────────────────────────

/// The periods of the totals, as the tags name them.
pub const PERIODS: [&str; 5] = ["today", "yesterday", "month", "last_month", "year"];

/// Every tag the engine writes, with its unit: what a page may show. The
/// validator of the project knows them as tags.
pub fn tag_ids(cfg: &EnergyConfig) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    let node = |id: &str, out: &mut Vec<(String, &'static str)>| {
        out.push((format!("energy.{id}.power"), "W"));
        for p in PERIODS {
            out.push((format!("energy.{id}.{p}"), "kWh"));
        }
    };
    for (n, _) in cfg.consumer_nodes() {
        node(&n.id, &mut out);
    }
    node(HOUSE, &mut out);
    out.push((format!("energy.{HOUSE}.unattributed_today"), "kWh"));
    if let Some(g) = &cfg.grid {
        out.push((format!("energy.{}.power", g.id), "W"));
        for p in [
            "import_today",
            "export_today",
            "import_month",
            "export_month",
        ] {
            out.push((format!("energy.{}.{p}", g.id), "kWh"));
        }
    }
    for p in &cfg.production {
        node(&p.id, &mut out);
    }
    for s in &cfg.storage {
        out.push((format!("energy.{}.power", s.id), "W"));
        out.push((format!("energy.{}.charge_today", s.id), "kWh"));
        out.push((format!("energy.{}.discharge_today", s.id), "kWh"));
    }
    if !cfg.production.is_empty() {
        out.push(("energy.self_consumption_today".into(), "kWh"));
        out.push(("energy.self_sufficiency_today".into(), "%"));
    }
    out
}

/// The element ids a node sums: itself when it measures, else its children.
pub fn node_elements(cfg: &EnergyConfig, measured: &[String], node: &str) -> Vec<String> {
    if measured.iter().any(|m| m == node) {
        return vec![node.to_string()];
    }
    fn under(n: &hmi_core::project::EnergyNode, measured: &[String], out: &mut Vec<String>) {
        if measured.contains(&n.id) {
            out.push(n.id.clone());
        } else {
            for c in &n.children {
                under(c, measured, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some((n, _)) = cfg.consumer_nodes().into_iter().find(|(n, _)| n.id == node) {
        under(n, measured, &mut out);
    }
    out
}

/// The children of a node: the top consumers for the house, the children for a
/// consumer node.
pub fn node_children(cfg: &EnergyConfig, node: &str) -> Vec<(String, String)> {
    let named = |n: &hmi_core::project::EnergyNode| {
        (
            n.id.clone(),
            if n.name.is_empty() {
                n.id.clone()
            } else {
                n.name.clone()
            },
        )
    };
    if node == HOUSE {
        return cfg.consumers.iter().map(named).collect();
    }
    cfg.consumer_nodes()
        .into_iter()
        .find(|(n, _)| n.id == node)
        .map(|(n, _)| n.children.iter().map(named).collect())
        .unwrap_or_default()
}

fn total(c: &rusqlite::Connection, ids: &[String], from: i64, to: i64) -> Row {
    let mut r = Row::default();
    for id in ids {
        r.add(store::sum(c, id, from, to));
    }
    r
}

fn round3(x: f64) -> TagValue {
    TagValue::Float((x * 1000.0).round() / 1000.0)
}

/// The tags of the totals: every node and element, the house and its part not
/// attributed, self consumption and self sufficiency. Computed with the
/// database in hand, written after: a connection does not cross an `await`.
fn totals(
    c: &rusqlite::Connection,
    cfg: &EnergyConfig,
    measured: &[String],
    now: i64,
) -> Vec<(String, f64)> {
    let today = calendar::start_of(Grain::Day, now);
    let month = calendar::start_of(Grain::Month, now);
    let periods = [
        ("today", today, now + 1),
        ("yesterday", calendar::previous(Grain::Day, today), today),
        ("month", month, now + 1),
        ("last_month", calendar::previous(Grain::Month, month), month),
        ("year", calendar::start_of(Grain::Year, now), now + 1),
    ];
    let mut out: Vec<(String, f64)> = Vec::new();
    let mut set = |id: String, v: f64| out.push((id, v));
    let mut nodes: Vec<String> = cfg
        .consumer_nodes()
        .iter()
        .map(|(n, _)| n.id.clone())
        .collect();
    nodes.push(HOUSE.to_string());
    for n in &nodes {
        let ids = node_elements(cfg, measured, n);
        if ids.is_empty() {
            continue;
        }
        for (name, from, to) in periods {
            set(
                format!("energy.{n}.{name}"),
                total(c, &ids, from, to).kwh_in,
            );
        }
    }
    let house_today = total(c, &[HOUSE.to_string()], today, now + 1).kwh_in;
    let tops: f64 = cfg
        .consumers
        .iter()
        .map(|n| total(c, &node_elements(cfg, measured, &n.id), today, now + 1).kwh_in)
        .sum();
    set(
        format!("energy.{HOUSE}.unattributed_today"),
        (house_today - tops).max(0.0),
    );
    let mut import = 0.0;
    let mut export = 0.0;
    if let Some(g) = &cfg.grid {
        for (name, from, to) in [("today", today, now + 1), ("month", month, now + 1)] {
            let r = total(c, std::slice::from_ref(&g.id), from, to);
            set(format!("energy.{}.import_{name}", g.id), r.kwh_in);
            set(format!("energy.{}.export_{name}", g.id), r.kwh_out);
            if name == "today" {
                (import, export) = (r.kwh_in, r.kwh_out);
            }
        }
    }
    let mut produced = 0.0;
    for p in &cfg.production {
        for (name, from, to) in periods {
            let r = total(c, std::slice::from_ref(&p.id), from, to);
            set(format!("energy.{}.{name}", p.id), r.kwh_in);
            if name == "today" {
                produced += r.kwh_in;
            }
        }
    }
    for s in &cfg.storage {
        let r = total(c, std::slice::from_ref(&s.id), today, now + 1);
        set(format!("energy.{}.charge_today", s.id), r.kwh_in);
        set(format!("energy.{}.discharge_today", s.id), r.kwh_out);
    }
    if !cfg.production.is_empty() {
        let (own, pct) = self_use(produced, export, house_today, import);
        set("energy.self_consumption_today".into(), own);
        set("energy.self_sufficiency_today".into(), pct);
    }
    out
}

/// Self-consumption (kWh: the production the house used, not exported) and
/// self-sufficiency (%: the part of the house not taken from the grid). One
/// rule for the tags `*_today` and for the object «Energy».
pub fn self_use(produced: f64, export: f64, house: f64, import: f64) -> (f64, f64) {
    let own = (produced - export).max(0.0);
    let pct = if house > 0.0 {
        ((house - import).max(0.0) / house * 100.0).min(100.0)
    } else {
        0.0
    };
    (own, pct)
}

async fn publish_totals(db: &TagDb, values: Vec<(String, f64)>) {
    for (id, v) in values {
        db.set_tipizzato(id, round3(v), TagQuality::Good).await;
    }
}

/// The power tags: each element, each group (the sum of its children).
async fn publish_power(db: &TagDb, engine: &Engine, cfg: &EnergyConfig, now: i64) {
    let mut by_id: HashMap<String, f64> = HashMap::new();
    for (i, e) in engine.elements.iter().enumerate() {
        if let Some(w) = engine.power_w(i, now) {
            by_id.insert(e.id.clone(), w);
        }
    }
    let measured: Vec<String> = by_id.keys().cloned().collect();
    let mut nodes: Vec<String> = cfg
        .consumer_nodes()
        .iter()
        .map(|(n, _)| n.id.clone())
        .collect();
    nodes.extend(engine.elements.iter().map(|e| e.id.clone()));
    nodes.sort();
    nodes.dedup();
    for n in nodes {
        let ids = if by_id.contains_key(&n) {
            vec![n.clone()]
        } else {
            node_elements(cfg, &measured, &n)
        };
        if ids.is_empty() {
            continue;
        }
        let w: f64 = ids.iter().filter_map(|i| by_id.get(i)).sum();
        db.set_tipizzato(
            format!("energy.{n}.power"),
            TagValue::Float(w.round()),
            TagQuality::Good,
        )
        .await;
    }
}

// ── The task of the open project ─────────────────────────────────────────────

struct Running {
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

/// What the API reads: the folder and the configuration of the project.
#[derive(Clone)]
pub struct Current {
    pub dir: PathBuf,
    pub cfg: Arc<EnergyConfig>,
    pub measured: Arc<Vec<String>>,
}

static RUNNING: LazyLock<Mutex<Option<Running>>> = LazyLock::new(Default::default);
static CURRENT: LazyLock<std::sync::RwLock<Option<Current>>> = LazyLock::new(Default::default);

/// The energy of the open project, for the API. `None` = no energy here.
pub fn current() -> Option<Current> {
    CURRENT.read().ok().and_then(|c| c.clone())
}

/// When the project opens: the engine starts if the project has an energy
/// section with something to measure.
pub async fn start(db: Arc<TagDb>, dir: &Path, project: &hmi_core::Project) {
    stop().await;
    let Some(cfg) = project.energy.clone() else {
        return;
    };
    let els = elements(&cfg, &project.tags, &project.types);
    if els.is_empty() {
        return;
    }
    let conn = match store::open(dir) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(dir = %dir.display(), "energy: the database does not open ({e}): no energy");
            return;
        }
    };
    let measured: Vec<String> = els
        .iter()
        .map(|e| e.id.clone())
        .chain((cfg.house_power_tag.is_none()).then(|| HOUSE.to_string()))
        .collect();
    let cfg = Arc::new(cfg);
    if let Ok(mut c) = CURRENT.write() {
        *c = Some(Current {
            dir: dir.to_path_buf(),
            cfg: cfg.clone(),
            measured: Arc::new(measured.clone()),
        });
    }
    tracing::info!(elements = els.len(), "energy: started");
    let cancel = CancellationToken::new();
    let task = tokio::spawn(run(
        db.clone(),
        db.subscribe(),
        conn,
        cfg,
        els,
        measured,
        cancel.clone(),
    ));
    *RUNNING.lock().await = Some(Running { cancel, task });
}

/// The minute in progress is written, and the engine stops. Before the tags of
/// the project are cleared.
pub async fn stop() {
    if let Ok(mut c) = CURRENT.write() {
        *c = None;
    }
    let Some(r) = RUNNING.lock().await.take() else {
        return;
    };
    r.cancel.cancel();
    let _ = r.task.await;
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

async fn run(
    db: Arc<TagDb>,
    mut rx: broadcast::Receiver<hmi_core::TagUpdate>,
    mut conn: rusqlite::Connection,
    cfg: Arc<EnergyConfig>,
    els: Vec<Element>,
    measured: Vec<String>,
    cancel: CancellationToken,
) {
    let mut engine = Engine::new(els, cfg.max_gap_s(), now_ms());
    // The counters saved: the difference recovers the time the runtime was off.
    for (i, e) in engine.elements.iter().enumerate() {
        engine.accs[i].last_in = store::read_counter(&conn, &e.id, "in");
        engine.accs[i].last_out = store::read_counter(&conn, &e.id, "out");
    }
    let tags: Vec<String> = engine.by_tag.keys().cloned().collect();
    let t0 = now_ms();
    for t in &tags {
        if let Some(s) = db.get(t).await {
            engine.value(t, &s, t0);
        }
    }
    let compact = |conn: &mut rusqlite::Connection| {
        let before = now_ms() - cfg.minute_days() as i64 * 86_400_000;
        match store::compact(conn, before) {
            Ok(n) if n > 0 => {
                tracing::info!(minutes = n, "energy: old minutes compacted into hours")
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("energy: compaction failed ({e})"),
        }
    };
    compact(&mut conn);
    let mut last_compaction = now_ms();
    let first = totals(&conn, &cfg, &measured, now_ms());
    publish_totals(&db, first).await;
    let mut beat = tokio::time::interval(BEAT);
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let now = now_ms();
                let rows = engine.close_minute(now);
                let start = engine.minute_start;
                if let Err(e) = store::write_minute(&mut conn, start, &rows) {
                    tracing::warn!("energy: the last minute was not written ({e})");
                }
                let _ = store::write_counters(&mut conn, &engine.counters());
                return;
            }
            u = rx.recv() => match u {
                Ok(u) => {
                    let now = now_ms();
                    for (id, st) in db.espandi_foglie(&u).await {
                        engine.value(&id, &st, now);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            },
            _ = beat.tick() => {
                let now = now_ms();
                let mut closed = false;
                while now >= engine.minute_start + 60_000 {
                    let end = engine.minute_start + 60_000;
                    let rows = engine.close_minute(end);
                    if let Err(e) = store::write_minute(&mut conn, engine.minute_start, &rows) {
                        tracing::warn!("energy: a minute was not written ({e})");
                    }
                    engine.minute_start = end;
                    closed = true;
                }
                for i in 0..engine.elements.len() {
                    engine.integrate(i, now);
                }
                publish_power(&db, &engine, &cfg, now).await;
                if closed {
                    let _ = store::write_counters(&mut conn, &engine.counters());
                    let values = totals(&conn, &cfg, &measured, now);
                    publish_totals(&db, values).await;
                }
                if now - last_compaction > 86_400_000 {
                    compact(&mut conn);
                    last_compaction = now;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: &str, role: Role, power: bool, counter: bool) -> Element {
        Element {
            id: id.into(),
            role,
            power_tag: power.then(|| format!("{id}.power")),
            counter_in: counter.then(|| format!("{id}.energy")),
            counter_out: None,
            power_to_kw: 0.001,
            counter_to_kwh: 1.0,
        }
    }

    fn good(v: f64, ts: i64) -> TagState {
        TagState {
            value: TagValue::Float(v),
            quality: TagQuality::Good,
            timestamp_ms: ts as u64,
        }
    }

    #[test]
    fn a_power_is_integrated_with_the_value_held() {
        let mut e = Engine::new(vec![el("tv", Role::Consumer, true, false)], 900, 0);
        e.value("tv.power", &good(600.0, 1), 0); // 600 W from 0
        e.value("tv.power", &good(0.0, 2), 30_000); // off after 30 s
        let rows = e.close_minute(60_000);
        let (_, r) = &rows[0];
        assert!((r.kwh_in - 0.6 * 30.0 / 3600.0).abs() < 1e-9, "{r:?}"); // 0.005 kWh
        assert!((r.covered_s - 60.0).abs() < 1e-6);
    }

    #[test]
    fn a_power_stops_past_the_gap_and_with_a_bad_quality() {
        let mut e = Engine::new(vec![el("a", Role::Consumer, true, false)], 10, 0);
        e.value("a.power", &good(1000.0, 1), 0);
        let rows = e.close_minute(60_000); // the value is 60 s old: past 10 s
        assert!(rows.is_empty() || rows[0].1.kwh_in == 0.0);
        let bad = TagState {
            value: TagValue::Float(1000.0),
            quality: TagQuality::Bad,
            timestamp_ms: 5,
        };
        e.value("a.power", &bad, 60_000);
        assert!(e.close_minute(70_000).is_empty());
    }

    #[test]
    fn a_counter_gives_the_difference_and_survives_a_reset() {
        let mut e = Engine::new(vec![el("tv", Role::Consumer, true, true)], 900, 0);
        e.value("tv.energy", &good(10.0, 1), 0);
        e.value("tv.energy", &good(10.5, 2), 20_000);
        e.value("tv.power", &good(5000.0, 3), 20_000); // the counter wins: no integral
        e.value("tv.energy", &good(0.2, 4), 40_000); // reset: 0.2 counted
        let rows = e.close_minute(60_000);
        assert!((rows[0].1.kwh_in - 0.7).abs() < 1e-9, "{:?}", rows);
        assert_eq!(rows[0].1.covered_s, 60.0);
    }

    #[test]
    fn a_counter_that_dips_and_returns_counts_only_what_is_above_the_old_maximum() {
        let mut e = Engine::new(vec![el("tv", Role::Consumer, false, true)], 900, 0);
        e.value("tv.energy", &good(1000.0, 1), 0);
        e.value("tv.energy", &good(0.0, 2), 10_000); // a read of zero
        e.value("tv.energy", &good(500.0, 3), 20_000); // on the way back
        e.value("tv.energy", &good(1000.4, 4), 30_000); // the true value, 0.4 more
        let rows = e.close_minute(60_000);
        assert!((rows[0].1.kwh_in - 0.4).abs() < 1e-9, "{:?}", rows);
    }

    #[test]
    fn a_restart_with_a_first_read_of_zero_does_not_count_the_counter() {
        // After a restart the last value comes from the database (the counter
        // was 263.79), the first read is zero, then the true value arrives.
        let mut e = Engine::new(vec![el("tv", Role::Consumer, false, true)], 900, 0);
        e.accs[0].last_in = Some(263.79);
        e.value("tv.energy", &good(0.0, 1), 1_000);
        e.value("tv.energy", &good(263.79, 2), 3_000);
        let rows = e.close_minute(60_000);
        assert!(rows[0].1.kwh_in.abs() < 1e-9, "{:?}", rows);
    }

    #[test]
    fn a_counter_that_went_down_is_saved_with_its_old_maximum() {
        // The runtime stops: the sources read zero, then the counters are saved.
        let mut e = Engine::new(vec![el("tv", Role::Consumer, false, true)], 900, 0);
        e.value("tv.energy", &good(263.79, 1), 0);
        e.value("tv.energy", &good(0.0, 2), 10_000);
        assert_eq!(e.counters(), vec![("tv".to_string(), "in", 263.79)]);
        // The next start: the saved maximum, then the true value: nothing counted.
        let mut n = Engine::new(vec![el("tv", Role::Consumer, false, true)], 900, 0);
        n.accs[0].last_in = Some(263.79);
        n.value("tv.energy", &good(263.8, 3), 1_000);
        let rows = n.close_minute(60_000);
        assert!((rows[0].1.kwh_in - 0.01).abs() < 1e-9, "{:?}", rows);
    }

    #[test]
    fn a_reset_counts_again_after_the_window() {
        let mut e = Engine::new(vec![el("tv", Role::Consumer, false, true)], 900, 0);
        e.value("tv.energy", &good(1000.0, 1), 0);
        e.value("tv.energy", &good(0.0, 2), 10_000);
        e.value("tv.energy", &good(0.5, 3), DIP_WINDOW_MS + 20_000); // window over
        e.value("tv.energy", &good(0.9, 4), DIP_WINDOW_MS + 30_000);
        let rows = e.close_minute(DIP_WINDOW_MS + 60_000);
        assert!((rows[0].1.kwh_in - 0.9).abs() < 1e-9, "{:?}", rows);
    }

    #[test]
    fn the_house_comes_from_the_roles() {
        let mut grid = el("grid", Role::Grid, true, false);
        grid.power_tag = Some("grid.power".into());
        let mut e = Engine::new(vec![grid, el("pv", Role::Production, true, false)], 900, 0);
        e.value("grid.power", &good(1000.0, 1), 0); // 1 kW import
        e.value("pv.power", &good(2000.0, 2), 0); // 2 kW produced
        let rows = e.close_minute(60_000);
        let house = rows.iter().find(|(id, _)| id == HOUSE).unwrap().1;
        assert!((house.kwh_in - 3.0 / 60.0).abs() < 1e-9, "{house:?}"); // 3 kW for a minute
    }

    #[test]
    fn the_unit_of_a_leaf_comes_from_its_member() {
        let tags: Vec<TagDef> = serde_yaml::from_str(
            "[{ id: plug.tv, type_ref: smart_plug }, { id: pdc, data_type: f64, unit: kW }]",
        )
        .unwrap();
        let types: Vec<TypeDef> = serde_yaml::from_str(
            "[{ id: smart_plug, members: [{ name: power, data_type: f64, unit: W }, { name: energy, data_type: f64, unit: kWh }] }]",
        )
        .unwrap();
        assert_eq!(
            unit_of("plug.tv.power", &tags, &types).as_deref(),
            Some("W")
        );
        assert_eq!(
            unit_of("plug.tv.energy", &tags, &types).as_deref(),
            Some("kWh")
        );
        assert_eq!(unit_of("pdc", &tags, &types).as_deref(), Some("kW"));
        assert_eq!(power_factor(Some("W")), 0.001);
        assert_eq!(counter_factor(Some("Wh")), 0.001);
    }

    /// The factors come from the list of units, with the case: «mW» is not
    /// «MW», and a unit that is not a power is W, as before.
    #[test]
    fn the_factors_follow_the_list_of_units() {
        assert_eq!(power_factor(Some("kW")), 1.0);
        assert_eq!(power_factor(Some(" kw ")), 1.0);
        assert_eq!(power_factor(Some("MW")), 1000.0);
        assert_eq!(power_factor(Some("mW")), 0.000001);
        assert_eq!(power_factor(Some("mw")), 0.001);
        assert_eq!(power_factor(Some("°C")), 0.001);
        assert_eq!(power_factor(None), 0.001);
        assert_eq!(counter_factor(Some("kWh")), 1.0);
        assert_eq!(counter_factor(Some("MWh")), 1000.0);
        assert_eq!(counter_factor(Some("mwh")), 1000.0);
        assert_eq!(counter_factor(Some("GWh")), 1000000.0);
        assert_eq!(counter_factor(None), 1.0);
    }

    /// The whole way: the engine starts on a project, a power comes, the
    /// project closes and the minute in progress is in the database; the
    /// totals are tags.
    #[tokio::test]
    async fn the_engine_writes_the_minute_when_the_project_closes() {
        let d = tempfile::tempdir().unwrap();
        let project: hmi_core::Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\ntags: [{ id: heater.w, data_type: f64, unit: W }]\nenergy: { consumers: [{ id: heater, power_tag: heater.w }] }\n",
        )
        .unwrap();
        let db = Arc::new(TagDb::new(64));
        db.semina("heater.w".into(), TagValue::Float(0.0)).await;
        start(db.clone(), d.path(), &project).await;
        assert!(current().is_some());
        db.set(
            "heater.w".into(),
            TagValue::Float(3_600_000.0),
            TagQuality::Good,
        )
        .await; // 3.6 MW: 1 kWh/s
        tokio::time::sleep(Duration::from_millis(300)).await;
        stop().await;
        assert!(current().is_none());
        let c = store::open(d.path()).unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let r = store::sum(&c, "heater", now - 120_000, now + 60_000);
        assert!(r.kwh_in > 0.1 && r.kwh_in < 2.0, "{r:?}");
        assert!(db.get("energy.heater.today").await.is_some());
    }

    #[test]
    fn a_group_sums_its_measured_children() {
        let cfg: EnergyConfig = serde_yaml::from_str(
            "consumers: [{ id: garage, name: Garage, children: [{ id: printer, power_tag: p.power }, { id: bench, children: [{ id: lab, power_tag: l.power }] }] }]",
        )
        .unwrap();
        let measured = vec!["printer".to_string(), "lab".to_string()];
        let mut ids = node_elements(&cfg, &measured, "garage");
        ids.sort();
        assert_eq!(ids, vec!["lab", "printer"]);
        assert_eq!(node_children(&cfg, HOUSE).len(), 1);
    }
}
