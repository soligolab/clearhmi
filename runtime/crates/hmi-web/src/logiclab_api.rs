//! `POST /api/logiclab/symbols` — the variables of the LogicLab PLC of this
//! device, for the discovery window of the IDE (phase 2a LogicLab, session 3).
//!
//! The body chooses where the table comes from:
//! - no `xml`: from the plugin inside LLExec (`@<socket>`, default
//!   `sws-llx-0`), with the state of the PLC and, on request, the current
//!   values of some paths (`values`);
//! - `xml`: a `PLC.sym.xml` uploaded from the PC, to prepare a project without
//!   the PLC (no values, no state).
//!
//! `check` lists the symbols of the source that must still exist: the answer
//! says which ones no longer resolve (after a download in LogicLab).
//!
//! The editor asks the connected device through `/api/remote/logiclab/symbols`.

use std::{collections::BTreeMap, time::Duration};

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use hmi_plugin_logiclab::{
    codec,
    discovery::{self, Node},
    sym::SymTable,
    transport::{Conn, PlcState, MAX_RANGES, MAX_READ},
};
use serde::{Deserialize, Serialize};

/// The most paths one request reads.
const MAX_VALUES: usize = 2000;

#[derive(Debug, Default, Deserialize)]
pub struct Domanda {
    #[serde(default)]
    pub socket: Option<String>,
    #[serde(default)]
    pub xml: Option<String>,
    #[serde(default)]
    pub check: Vec<String>,
    #[serde(default)]
    pub values: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Risposta {
    /// `plugin` or `file`.
    pub source: &'static str,
    pub code_id: String,
    /// `running`, `stopped`, `stopping` or `unknown`; absent for a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plc: Option<&'static str>,
    pub tree: Vec<Node>,
    /// The symbols of `check` that no longer resolve.
    pub missing: Vec<String>,
    /// Path → current value (only the paths of `values` that were read).
    pub values: BTreeMap<String, serde_json::Value>,
}

type Errore = (StatusCode, String);

fn stato(p: PlcState) -> &'static str {
    match p {
        PlcState::Running => "running",
        PlcState::Stopped => "stopped",
        PlcState::Stopping => "stopping",
        PlcState::Unknown => "unknown",
    }
}

fn socket_valido(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The values of `paths`: one READ per batch; a batch with an address that
/// cannot be read is read again one path at a time.
fn leggi_valori(
    conn: &mut Conn,
    t: &SymTable,
    paths: &[String],
) -> std::io::Result<BTreeMap<String, serde_json::Value>> {
    let mut out = BTreeMap::new();
    let punti: Vec<_> = paths
        .iter()
        .take(MAX_VALUES)
        .filter_map(|p| {
            let r = t.resolve(p)?;
            (r.size as usize <= MAX_READ).then_some((p.clone(), r))
        })
        .collect();
    let mut gruppi: Vec<Vec<usize>> = vec![];
    let (mut cur, mut bytes) = (vec![], 0usize);
    for (i, (_, r)) in punti.iter().enumerate() {
        let n = r.size as usize;
        if !cur.is_empty() && (cur.len() == MAX_RANGES || bytes + n > MAX_READ) {
            gruppi.push(std::mem::take(&mut cur));
            bytes = 0;
        }
        cur.push(i);
        bytes += n;
    }
    if !cur.is_empty() {
        gruppi.push(cur);
    }
    let mut ev = |_s, _e| {};
    let mut leggi = |conn: &mut Conn,
                     g: &[usize],
                     out: &mut BTreeMap<String, serde_json::Value>|
     -> std::io::Result<bool> {
        let ranges: Vec<(u64, u32)> = g
            .iter()
            .map(|&i| (punti[i].1.addr, punti[i].1.size))
            .collect();
        let d = conn.read(&ranges, &mut ev)?;
        if d.error != 0 {
            return Ok(false);
        }
        let mut off = 0usize;
        for &i in g {
            let (p, r) = &punti[i];
            let n = r.size as usize;
            if let Some(v) = d
                .bytes
                .get(off..off + n)
                .and_then(|b| codec::decode(t, &chrono::Local, &r.layout, b))
            {
                out.insert(p.clone(), serde_json::to_value(v).unwrap_or_default());
            }
            off += n;
        }
        Ok(true)
    };
    for g in &gruppi {
        if !leggi(conn, g, &mut out)? {
            for &i in g {
                leggi(conn, &[i], &mut out)?;
            }
        }
    }
    Ok(out)
}

fn rispondi(q: Domanda) -> Result<Risposta, Errore> {
    let (source, plc, xml, mut conn) = match q.xml {
        Some(xml) => ("file", None, xml, None),
        None => {
            let socket = q.socket.unwrap_or_else(|| "sws-llx-0".into());
            if !socket_valido(&socket) {
                return Err((StatusCode::BAD_REQUEST, "socket name not valid".into()));
            }
            let mut c = Conn::connect(&socket, Duration::from_secs(2)).map_err(|e| {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    format!("no LogicLab plugin on @{socket}: {e}"),
                )
            })?;
            let mut ev = |_s, _e| {};
            let (_, st) = c
                .hello(&mut ev)
                .map_err(|e| (StatusCode::BAD_GATEWAY, format!("plugin: {e}")))?;
            let xml = c
                .symbols(&mut ev)
                .map_err(|e| (StatusCode::BAD_GATEWAY, format!("PLC.sym.xml: {e}")))?;
            ("plugin", Some(stato(st.plc)), xml, Some(c))
        }
    };
    let t = SymTable::parse(&xml).map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;
    let missing = q
        .check
        .iter()
        .filter(|s| t.resolve(s).is_none())
        .cloned()
        .collect();
    let values = match conn.as_mut() {
        Some(c) if !q.values.is_empty() => leggi_valori(c, &t, &q.values)
            .map_err(|e| (StatusCode::BAD_GATEWAY, format!("read: {e}")))?,
        _ => BTreeMap::new(),
    };
    Ok(Risposta {
        source,
        code_id: t.code_id.clone(),
        plc,
        tree: discovery::tree(&t),
        missing,
        values,
    })
}

pub async fn post_symbols(Json(q): Json<Domanda>) -> Response {
    match tokio::task::spawn_blocking(move || rispondi(q)).await {
        Ok(Ok(r)) => Json(r).into_response(),
        Ok(Err((code, msg))) => (code, msg).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gives_the_tree_and_the_missing_symbols() {
        let xml = include_str!("../../hmi-plugin-logiclab/tests/data/sws_test2.sym.xml");
        let r = rispondi(Domanda {
            xml: Some(xml.into()),
            check: vec![
                "main.tstSt.inner.a".into(),
                "main.gone".into(),
                "main.tstOff[4]".into(),
            ],
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            (r.source, r.plc, r.code_id.as_str()),
            ("file", None, "0xF7BBC171")
        );
        assert_eq!(r.missing, ["main.gone", "main.tstOff[4]"]);
        assert!(r.tree.iter().any(|n| n.rel == "main.tstSt"));
        assert!(r.values.is_empty());
    }

    #[test]
    fn refuses_a_strange_socket_and_a_broken_file() {
        let e = rispondi(Domanda {
            socket: Some("../x".into()),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(e.0, StatusCode::BAD_REQUEST);
        let e = rispondi(Domanda {
            xml: Some("<nope".into()),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(e.0, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
