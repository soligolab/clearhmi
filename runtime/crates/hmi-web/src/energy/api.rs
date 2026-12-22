//! The routes of the energy (05-12-2026): what the object «Energy» of a page and
//! the configuration of the IDE read. Read-only; they answer 409 where no
//! engine runs (an IDE instance: the IDE in the cloud asks the linked panel,
//! through `/api/remote/energy/...`).
//!
//! - `GET /api/energy/series?node&from&to&grain&children`: the energy of a node
//!   per bucket (minute, hour, day, month, year in the local time); with
//!   `children=true` also each child, and the part not attributed;
//! - `GET /api/energy/breakdown?node&from&to`: the node, its children, and the
//!   part not attributed;
//! - `GET /api/energy/status`: the elements, how each is measured, and the
//!   coverage of the last 7 days;
//! - `GET /api/energy/summary?from&to`: the totals of a period by role (house,
//!   grid in and out, production, storage), with self-consumption and
//!   self-sufficiency (06-12-2026, the tiles of the object «Energy»).

use axum::{
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{json, Value};

use super::calendar::{self, Grain};
use super::store::{self, Row};
use super::{current, node_children, node_elements, self_use, Current, HOUSE};

/// The most buckets in one answer.
const MAX_BUCKETS: usize = 2000;

fn read_only(cur: &Current) -> Result<Connection, String> {
    Connection::open_with_flags(cur.dir.join(store::FILE), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("energy database: {e}"))
}

fn no_energy() -> Response {
    (
        StatusCode::CONFLICT,
        "no energy here: the project has no energy section, or this is an IDE instance",
    )
        .into_response()
}

fn ids_of(cur: &Current, node: &str) -> Vec<String> {
    node_elements(&cur.cfg, &cur.measured, node)
}

fn sum_ids(c: &Connection, ids: &[String], from: i64, to: i64) -> Row {
    let mut r = Row::default();
    for id in ids {
        r.add(store::sum(c, id, from, to));
    }
    r
}

fn bucket_json(start: i64, r: Row) -> Value {
    json!({ "start_ms": start, "kwh_in": r.kwh_in, "kwh_out": r.kwh_out, "covered_s": r.covered_s })
}

/// The buckets of a set of elements.
fn series_of(c: &Connection, ids: &[String], grain: Grain, from: i64, to: i64) -> Vec<(i64, Row)> {
    if grain == Grain::Minute {
        let mut by: std::collections::BTreeMap<i64, Row> = Default::default();
        for id in ids {
            for (t, r) in store::minutes(c, id, from, to) {
                by.entry(t).or_default().add(r);
            }
        }
        return by.into_iter().collect();
    }
    calendar::buckets(grain, from, to)
        .into_iter()
        .map(|(s, e)| (s, sum_ids(c, ids, s.max(from), e.min(to))))
        .collect()
}

#[derive(Deserialize)]
pub struct SeriesQuery {
    pub node: String,
    pub from: i64,
    pub to: i64,
    pub grain: String,
    #[serde(default)]
    pub children: bool,
}

pub async fn series(Query(q): Query<SeriesQuery>) -> Response {
    let Some(cur) = current() else {
        return no_energy();
    };
    let Some(grain) = Grain::parse(&q.grain) else {
        return (
            StatusCode::BAD_REQUEST,
            "grain: minute, hour, day, month or year",
        )
            .into_response();
    };
    if q.to <= q.from {
        return (StatusCode::BAD_REQUEST, "to must be after from").into_response();
    }
    let span_minutes = ((q.to - q.from) / 60_000) as usize;
    if grain == Grain::Minute && span_minutes > MAX_BUCKETS
        || calendar::buckets(grain, q.from, q.to).len() > MAX_BUCKETS
    {
        return (
            StatusCode::BAD_REQUEST,
            format!("too many buckets: at most {MAX_BUCKETS}"),
        )
            .into_response();
    }
    let out = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let c = read_only(&cur)?;
        let ids = ids_of(&cur, &q.node);
        let own = series_of(&c, &ids, grain, q.from, q.to);
        let mut body = json!({
            "node": q.node, "grain": q.grain,
            "buckets": own.iter().map(|(s, r)| bucket_json(*s, *r)).collect::<Vec<_>>(),
        });
        if q.children {
            let mut kids = Vec::new();
            let mut sum_children: std::collections::BTreeMap<i64, f64> = Default::default();
            for (id, name) in node_children(&cur.cfg, &q.node) {
                let s = series_of(&c, &ids_of(&cur, &id), grain, q.from, q.to);
                for (t, r) in &s {
                    *sum_children.entry(*t).or_default() += r.kwh_in;
                }
                kids.push(json!({ "id": id, "name": name,
                    "buckets": s.iter().map(|(t, r)| bucket_json(*t, *r)).collect::<Vec<_>>() }));
            }
            body["children"] = Value::Array(kids);
            // Not attributed: what the node measures and no child explains.
            if cur.measured.iter().any(|m| m == &q.node) || q.node == HOUSE {
                body["unattributed"] = own
                    .iter()
                    .map(|(t, r)| json!({ "start_ms": t,
                        "kwh_in": (r.kwh_in - sum_children.get(t).copied().unwrap_or(0.0)).max(0.0) }))
                    .collect();
            }
        }
        Ok(body)
    })
    .await;
    match out {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// A node, its children and the part not attributed, in a period.
pub fn breakdown_of(c: &Connection, cur: &Current, node: &str, from: i64, to: i64) -> Value {
    let total = sum_ids(c, &ids_of(cur, node), from, to);
    let mut kids = Vec::new();
    let mut sum = 0.0;
    for (id, name) in node_children(&cur.cfg, node) {
        let r = sum_ids(c, &ids_of(cur, &id), from, to);
        sum += r.kwh_in;
        kids.push(json!({ "id": id, "name": name, "kwh": r.kwh_in }));
    }
    let unattributed = (cur.measured.iter().any(|m| m == node) || node == HOUSE)
        .then(|| (total.kwh_in - sum).max(0.0));
    json!({ "node": node, "kwh_in": total.kwh_in, "kwh_out": total.kwh_out,
        "covered_s": total.covered_s, "children": kids, "unattributed": unattributed })
}

/// The totals by role and the breakdown of the house in a period: what the
/// section `energy` of a report reads (15-12-2026). It opens the database:
/// call it from a blocking task.
pub fn period_totals(cur: &Current, from: i64, to: i64) -> Result<(Value, Value), String> {
    let c = read_only(cur)?;
    Ok((
        summary_of(&c, cur, from, to),
        breakdown_of(&c, cur, HOUSE, from, to),
    ))
}

#[derive(Deserialize)]
pub struct BreakdownQuery {
    pub node: String,
    pub from: i64,
    pub to: i64,
}

pub async fn breakdown(Query(q): Query<BreakdownQuery>) -> Response {
    let Some(cur) = current() else {
        return no_energy();
    };
    let out = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let c = read_only(&cur)?;
        Ok(breakdown_of(&c, &cur, &q.node, q.from, q.to))
    })
    .await;
    match out {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn status() -> Response {
    let Some(cur) = current() else {
        return no_energy();
    };
    let out = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let c = read_only(&cur)?;
        let now = chrono::Utc::now().timestamp_millis();
        let week = 7.0 * 86_400.0;
        let elements: Vec<Value> = cur
            .measured
            .iter()
            .map(|id| {
                let r = store::sum(&c, id, now - 7 * 86_400_000, now);
                json!({ "id": id, "coverage_7d_pct": (r.covered_s / week * 100.0).min(100.0) })
            })
            .collect();
        Ok(json!({ "elements": elements, "minute_days": cur.cfg.minute_days() }))
    })
    .await;
    match out {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
pub struct SummaryQuery {
    pub from: i64,
    pub to: i64,
}

/// The totals of a period by role. A role the project does not have is `null`.
pub fn summary_of(c: &Connection, cur: &Current, from: i64, to: i64) -> Value {
    let one = |id: &str| store::sum(c, id, from, to);
    let house = sum_ids(c, &ids_of(cur, HOUSE), from, to).kwh_in;
    let grid = cur.cfg.grid.as_ref().map(|g| one(&g.id));
    let production = (!cur.cfg.production.is_empty()).then(|| {
        cur.cfg
            .production
            .iter()
            .map(|p| one(&p.id).kwh_in)
            .sum::<f64>()
    });
    let storage = (!cur.cfg.storage.is_empty()).then(|| {
        let mut r = Row::default();
        for s in &cur.cfg.storage {
            r.add(one(&s.id));
        }
        r
    });
    let (own, pct) = match production {
        Some(p) => {
            let g = grid.unwrap_or_default();
            let (o, s) = self_use(p, g.kwh_out, house, g.kwh_in);
            (Some(o), Some(s))
        }
        None => (None, None),
    };
    json!({
        "house": house,
        "grid_import": grid.map(|g| g.kwh_in),
        "grid_export": grid.map(|g| g.kwh_out),
        "production": production,
        "storage_charge": storage.map(|s| s.kwh_in),
        "storage_discharge": storage.map(|s| s.kwh_out),
        "self_consumption": own,
        "self_sufficiency_pct": pct,
    })
}

pub async fn summary(Query(q): Query<SummaryQuery>) -> Response {
    let Some(cur) = current() else {
        return no_energy();
    };
    if q.to <= q.from {
        return (StatusCode::BAD_REQUEST, "to must be after from").into_response();
    }
    let out = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let c = read_only(&cur)?;
        Ok(summary_of(&c, &cur, q.from, q.to))
    })
    .await;
    match out {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The tiles of a period: 10 kWh of house, 4 from the grid, 2 exported,
    /// 8 produced → 6 self-consumed, 60 % self-sufficient.
    #[test]
    fn the_summary_gives_the_totals_by_role() {
        let d = tempfile::tempdir().unwrap();
        let mut c = store::open(d.path()).unwrap();
        let row = |i: f64, o: f64| Row {
            kwh_in: i,
            kwh_out: o,
            covered_s: 60.0,
        };
        store::write_minute(
            &mut c,
            60_000,
            &[
                ("house".into(), row(10.0, 0.0)),
                ("grid".into(), row(4.0, 2.0)),
                ("pv".into(), row(8.0, 0.0)),
            ],
        )
        .unwrap();
        let cfg: hmi_core::EnergyConfig = serde_yaml::from_str(
            "grid: { id: grid, power_tag: g.w }\nproduction: [{ id: pv, power_tag: pv.w }]",
        )
        .unwrap();
        let cur = Current {
            dir: d.path().to_path_buf(),
            cfg: Arc::new(cfg),
            measured: Arc::new(vec!["grid".into(), "pv".into(), "house".into()]),
        };
        let v = summary_of(&c, &cur, 0, 120_000);
        assert_eq!(v["house"], 10.0);
        assert_eq!(v["grid_import"], 4.0);
        assert_eq!(v["grid_export"], 2.0);
        assert_eq!(v["production"], 8.0);
        assert_eq!(v["self_consumption"], 6.0);
        assert_eq!(v["self_sufficiency_pct"], 60.0);
        assert!(v["storage_charge"].is_null());
    }
}
