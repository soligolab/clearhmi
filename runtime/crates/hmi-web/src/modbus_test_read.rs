//! `POST /api/sources/modbus/read`: the test read of a Modbus device (05-12-2026,
//! plan `docs/plans/2026-12-05-valori-live-dei-dispositivi.md`, phase 1).
//!
//! The IDE sends the bus as it is in the draft (a `SourceDef`, saved or not),
//! the device (unit, order, timeout) and its mapping rows; the runtime reads
//! them once and answers with a value or an error per row. No tag is written.
//! The work is in `hmi_plugin_modbus::test_read`: through the running bus on
//! the same line, or a temporary connection.
//!
//! In the cloud the gateway does not see the field: the IDE calls
//! `/api/remote/sources/modbus/read`, and the panel does the read.
//!
//! `POST /api/sources/modbus/setup` («Applica ora», 17-12-2026, plan
//! `docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md`, phase
//! 2) writes the setup of one device now, the same way: through the running
//! bus or a temporary connection. Admin only: it writes to a real module.
//!
//! `POST /api/sources/modbus/messa-in-servizio` (17-12-2026, same plan, phase
//! 4) writes a new address, baud and parity into a module and saves them:
//! the recipe the IDE compiles from the catalogue
//! (`hmi_plugin_modbus::messa_in_servizio`). Same rules as the setup: Admin,
//! audit, 409 in the cloud and with a busy line. A bus that runs on the port
//! at another serial lends its port for the time of the request (phase 5,
//! `hmi_plugin_modbus::prestito`).

use axum::{
    extract::{Extension, Json, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use hmi_core::SourceDef;
use hmi_plugin_modbus::messa_in_servizio::{self as mis, Commission, Errore, Rifiuto};
use hmi_plugin_modbus::test_read::{self, ApplySetup, TestRead};
use hmi_plugin_modbus::EsitoParametro;
use serde::Deserialize;
use serde_json::json;

use crate::router::{AppState, AuthUser};

#[derive(Deserialize)]
pub struct TestReadBody {
    /// The bus, as in the draft of the IDE.
    pub source: serde_json::Value,
    #[serde(flatten)]
    pub read: TestRead,
}

/// `{ rows: [{value?, error?}] }`, or `{ error }` when the bus cannot be read
/// at all (port, connection). Both with 200: the IDE shows the reason.
pub async fn handler(State(s): State<AppState>, Json(b): Json<TestReadBody>) -> Response {
    if s.supervisor.e_nel_cloud() {
        return (
            StatusCode::CONFLICT,
            "nel cloud la lettura di prova la fa il pannello collegato",
        )
            .into_response();
    }
    let source: SourceDef = match serde_json::from_value(b.source) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bus non valido: {e}")).into_response(),
    };
    let esito = match source {
        SourceDef::ModbusRtu(c) => test_read::read_rtu(&c, b.read).await,
        SourceDef::ModbusTcp(c) => test_read::read_tcp(&c, b.read).await,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "la lettura di prova vale per i bus Modbus",
            )
                .into_response();
        }
    };
    match esito {
        Ok(rows) => Json(json!({ "rows": rows })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

#[derive(Deserialize)]
pub struct SetupBody {
    /// The bus, as in the draft of the IDE.
    pub source: serde_json::Value,
    #[serde(flatten)]
    pub setup: ApplySetup,
}

/// «Applica ora»: `{ results: [{nome, outcome, …}] }`, one per parameter in
/// order, or `{ error }` when the bus cannot be reached at all. Both with 200:
/// the IDE shows the reason. 409 in the cloud (the panel does it) and while
/// another write of the IDE runs on the same line.
pub async fn setup_handler(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(b): Json<SetupBody>,
) -> Response {
    if s.supervisor.e_nel_cloud() {
        return (
            StatusCode::CONFLICT,
            "nel cloud il setup del modulo lo scrive il pannello collegato",
        )
            .into_response();
    }
    let source: SourceDef = match serde_json::from_value(b.source) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bus non valido: {e}")).into_response(),
    };
    let (endpoint, source_id) = match &source {
        SourceDef::ModbusRtu(c) => (test_read::endpoint_rtu(c), c.id.clone()),
        SourceDef::ModbusTcp(c) => (test_read::endpoint_tcp(c), c.id.clone()),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "il setup del modulo vale per i bus Modbus",
            )
                .into_response();
        }
    };
    let Some(_line) = test_read::reserve(&endpoint) else {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "code": "modbus_line_busy",
                "message": "another module write is running on this line",
            })),
        )
            .into_response();
    };
    let unit_id = b.setup.unit_id;
    let names: Vec<String> = b.setup.setup.iter().map(|p| p.nome.clone()).collect();
    tracing::info!(source = %source_id, unit_id, %endpoint, user = %user.username, parameters = names.len(),
        "Modbus: apply the module setup now");
    let esito = match source {
        SourceDef::ModbusRtu(c) => test_read::apply_rtu(&c, b.setup).await,
        SourceDef::ModbusTcp(c) => test_read::apply_tcp(&c, b.setup).await,
        _ => unreachable!("checked above"),
    };
    let count = |r: &[hmi_plugin_modbus::EsitoSetup], f: fn(&EsitoParametro) -> bool| {
        r.iter().filter(|e| f(&e.outcome)).count()
    };
    let detail = match &esito {
        Ok(r) => json!({
            "source": source_id, "unit_id": unit_id, "endpoint": endpoint, "parameters": names,
            "written": count(r, |o| matches!(o, EsitoParametro::Written { .. })),
            "refused": count(r, |o| matches!(o, EsitoParametro::Refused { .. })),
            "no_answer": count(r, |o| matches!(o, EsitoParametro::NoAnswer)),
        }),
        Err(e) => json!({
            "source": source_id, "unit_id": unit_id, "endpoint": endpoint, "parameters": names,
            "error": e.to_string(),
        }),
    };
    s.audit
        .log("modbus.setup", Some(user.username.clone()), detail);
    match esito {
        Ok(results) => Json(json!({ "results": results })).into_response(),
        Err(e) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

#[derive(Deserialize)]
pub struct CommissionBody {
    /// The bus, as in the draft of the IDE.
    pub source: serde_json::Value,
    #[serde(flatten)]
    pub req: Commission,
}

/// A refusal of the commissioning: nothing went on the wire. A code the IDE
/// translates (`apiError.<code>`), and the values of its sentence.
fn refusal(r: &Rifiuto) -> Response {
    let (status, body) = match r {
        Rifiuto::Invalid(m) => (
            StatusCode::BAD_REQUEST,
            json!({"code": "modbus_recipe_invalid", "message": m}),
        ),
        Rifiuto::AddressConflict { nome, unit_id } => (
            StatusCode::CONFLICT,
            json!({
                "code": "modbus_address_conflict",
                "message": "another device of the bus answers at this address and serial",
                "nome": if nome.trim().is_empty() { unit_id.to_string() } else { nome.clone() },
                "unit": unit_id,
            }),
        ),
        Rifiuto::PortBusy { device } => (
            StatusCode::CONFLICT,
            json!({
                "code": "modbus_port_busy",
                "message": "the serial port is busy: another program or another request uses it",
                "device": device,
            }),
        ),
    };
    (status, Json(body)).into_response()
}

/// The commissioning of a module: `{ steps: [{step, nome, indirizzo,
/// outcome, …}], completed }`, one per step in order, or `{ error }` when the
/// module cannot be reached at all. Both with 200: the IDE shows the reason.
/// 409 in the cloud (the panel does it), with a busy line, an address
/// conflict or a port held by another program.
pub async fn commissioning_handler(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(b): Json<CommissionBody>,
) -> Response {
    if s.supervisor.e_nel_cloud() {
        return (
            StatusCode::CONFLICT,
            "nel cloud la messa in servizio la fa il pannello collegato",
        )
            .into_response();
    }
    let source: SourceDef = match serde_json::from_value(b.source) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bus non valido: {e}")).into_response(),
    };
    let SourceDef::ModbusRtu(cfg) = source else {
        return (
            StatusCode::BAD_REQUEST,
            "la messa in servizio vale per i bus Modbus RTU",
        )
            .into_response();
    };
    let endpoint = test_read::endpoint_rtu(&cfg);
    let Some(_line) = test_read::reserve(&endpoint) else {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "code": "modbus_line_busy",
                "message": "another module write is running on this line",
            })),
        )
            .into_response();
    };
    let r = &b.req.ricetta;
    let mut detail = json!({
        "source": cfg.id, "endpoint": endpoint, "device": b.req.dispositivo, "mode": r.modo,
        "current": r.attuale, "new": r.nuovo,
    });
    tracing::info!(source = %cfg.id, %endpoint, user = %user.username, mode = %r.modo,
        current_unit = r.attuale.unit_id, current_baud = r.attuale.seriale.baud_rate,
        new_unit = r.nuovo.unit_id, "Modbus: commission a module");
    let esito = mis::commission_rtu(&cfg, b.req).await;
    match &esito {
        Ok(steps) => {
            detail["completed"] = json!(mis::completed(steps));
            detail["steps"] = json!(steps);
        }
        Err(Errore::Rifiuto(r)) => detail["refused"] = json!(format!("{r:?}")),
        Err(Errore::Guasto(e)) => detail["error"] = json!(e.to_string()),
    }
    s.audit
        .log("modbus.commissioning", Some(user.username.clone()), detail);
    match esito {
        Ok(steps) => {
            Json(json!({ "completed": mis::completed(&steps), "steps": steps })).into_response()
        }
        Err(Errore::Rifiuto(r)) => refusal(&r),
        Err(Errore::Guasto(e)) => Json(json!({ "error": e.to_string() })).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admin() -> AuthUser {
        AuthUser {
            username: "anna".into(),
            role: hmi_auth::Role::Admin,
            must_change_password: false,
            allowed_zones: vec![],
            amministratore_piattaforma: false,
        }
    }

    fn body(source: serde_json::Value) -> SetupBody {
        serde_json::from_value(json!({
            "source": source,
            "unit_id": 1,
            "timeout_ms": 100,
            "setup": [{"nome": "a", "indirizzo": 10, "valore": 3}],
        }))
        .unwrap()
    }

    fn rtu(device: &str) -> serde_json::Value {
        json!({"kind": "modbus_rtu", "id": "linea", "device": device})
    }

    /// In the cloud the container does not see the field: 409, as the read.
    #[tokio::test]
    async fn in_the_cloud_the_setup_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        s.supervisor.imposta_nel_cloud(true);
        let r = setup_handler(
            State(s),
            Extension(admin()),
            Json(body(rtu("/dev/null-cloud"))),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
    }

    /// A second write on the same line while the first runs: 409 with a code
    /// the IDE translates.
    #[tokio::test]
    async fn a_second_write_on_the_same_line_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let _first = test_read::reserve("rtu:/dev/sws-test-busy").unwrap();
        let r = setup_handler(
            State(s),
            Extension(admin()),
            Json(body(rtu("/dev/sws-test-busy"))),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
        let b = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["code"], "modbus_line_busy");
    }

    /// A port that does not open: 200 with the reason, and the line is free
    /// again after the request.
    #[tokio::test]
    async fn a_port_that_does_not_open_gives_the_reason_and_frees_the_line() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let device = "/dev/sws-test-no-such-port";
        let r = setup_handler(State(s), Extension(admin()), Json(body(rtu(device)))).await;
        assert_eq!(r.status(), StatusCode::OK);
        let b = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert!(v["error"].as_str().unwrap().contains(device), "{v}");
        assert!(test_read::reserve(&format!("rtu:{device}")).is_some());
    }

    #[tokio::test]
    async fn a_bus_that_is_not_modbus_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let host = json!({"kind": "host", "id": "h"});
        let r = setup_handler(State(s), Extension(admin()), Json(body(host))).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    }

    fn commission(source: serde_json::Value, baud: u32) -> CommissionBody {
        serde_json::from_value(json!({
            "source": source,
            "dispositivo": "analizzatore",
            "timeout_ms": 100,
            "ricetta": {
                "modo": "dip_1_0",
                "attuale": {"unit_id": 1, "seriale": {"baud_rate": baud, "parity": "N", "data_bits": 8, "stop_bits": 1}},
                "scritture": [{"nome": "indirizzo_modbus", "indirizzo": 2, "valore": 5}],
                "salva": [{"nome": "comando", "indirizzo": 251, "valore": 49600}],
                "effetto": "riaccensione",
                "nuovo": {"unit_id": 5, "seriale": {"baud_rate": 9600, "parity": "N", "data_bits": 8, "stop_bits": 1}},
            },
        }))
        .unwrap()
    }

    async fn json_of(r: Response) -> serde_json::Value {
        let b = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        serde_json::from_slice(&b).unwrap()
    }

    #[tokio::test]
    async fn in_the_cloud_the_commissioning_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        s.supervisor.imposta_nel_cloud(true);
        let r = commissioning_handler(
            State(s),
            Extension(admin()),
            Json(commission(rtu("/dev/null-cloud-mis"), 9600)),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn a_commissioning_on_a_busy_line_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let _first = test_read::reserve("rtu:/dev/sws-test-mis-busy").unwrap();
        let r = commissioning_handler(
            State(s),
            Extension(admin()),
            Json(commission(rtu("/dev/sws-test-mis-busy"), 9600)),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
        assert_eq!(json_of(r).await["code"], "modbus_line_busy");
    }

    /// A bus runs on the port at 9600, the recipe talks at 38400: the bus is
    /// asked for its port (phase 5). A bus that does not lend it (here a fake
    /// session drops the request): 200 with the reason, and the line is free
    /// again.
    #[tokio::test]
    async fn another_serial_on_a_running_bus_asks_for_the_port() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let device = "/dev/sws-test-mis-lending";
        let cfg: hmi_core::ModbusRtuConfig =
            serde_json::from_value(json!({"id": "linea", "device": device, "baud_rate": 9600}))
                .unwrap();
        let running = test_read::register_rtu(&cfg);
        let bus = async {
            let job = running.rx.lock().await.recv().await.unwrap();
            assert!(matches!(job, test_read::Job::Lend(_)));
        };
        let (r, ()) = tokio::join!(
            commissioning_handler(
                State(s),
                Extension(admin()),
                Json(commission(rtu(device), 38400)),
            ),
            bus
        );
        assert_eq!(r.status(), StatusCode::OK);
        let v = json_of(r).await;
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("non ha prestato la porta"),
            "{v}"
        );
        assert!(test_read::reserve(&format!("rtu:{device}")).is_some());
    }

    /// Another device of the draft at the current address and serial: 409
    /// with its name.
    #[tokio::test]
    async fn an_address_conflict_is_refused_with_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let source = json!({
            "kind": "modbus_rtu", "id": "linea", "device": "/dev/sws-test-mis-conflict",
            "devices": [{"unit_id": 1, "nome": "contatore"}, {"unit_id": 5, "nome": "analizzatore"}],
        });
        let r = commissioning_handler(State(s), Extension(admin()), Json(commission(source, 9600)))
            .await;
        assert_eq!(r.status(), StatusCode::CONFLICT);
        let v = json_of(r).await;
        assert_eq!(v["code"], "modbus_address_conflict");
        assert_eq!(v["nome"], "contatore");
        assert_eq!(v["unit"], 1);
    }

    #[tokio::test]
    async fn a_bad_recipe_is_a_bad_request() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let mut b = commission(rtu("/dev/sws-test-mis-bad"), 9600);
        b.req.ricetta.scritture.clear();
        let r = commissioning_handler(State(s), Extension(admin()), Json(b)).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        assert_eq!(json_of(r).await["code"], "modbus_recipe_invalid");
    }

    /// No bus, and the port does not exist: 200 with the reason.
    #[tokio::test]
    async fn a_commissioning_port_that_does_not_open_gives_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let device = "/dev/sws-test-mis-no-such-port";
        let r = commissioning_handler(
            State(s),
            Extension(admin()),
            Json(commission(rtu(device), 38400)),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
        let v = json_of(r).await;
        assert!(v["error"].as_str().unwrap().contains(device), "{v}");
    }

    /// The commissioning is for serial buses only.
    #[tokio::test]
    async fn a_commissioning_on_tcp_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let tcp = json!({"kind": "modbus_tcp", "id": "t", "host": "127.0.0.1", "port": 502});
        let r =
            commissioning_handler(State(s), Extension(admin()), Json(commission(tcp, 9600))).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    }
}
