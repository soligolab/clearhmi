//! Source `http_probe`: an HTTP GET to each target, to know if a device
//! answers (plan docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md).
//!
//! Each target has its own task, so a device that does not answer does not
//! delay the others: one request at a time per target, one target per task.
//! Only the status 200 is a good answer, as `curl -k` in the Python bench.

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use hmi_core::{HttpProbeConfig, HttpProbeTarget, TagDb, TagQuality, TagValue};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

/// The result of one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// HTTP status; 0 = no answer (timeout, connection refused, bad URL).
    pub status: u16,
    /// Time from the start of the request to the answer, in ms.
    pub elapsed_ms: u64,
}

impl Probe {
    pub fn ok(&self) -> bool {
        self.status == 200
    }
}

/// One HTTP GET. The body is not read: the status is enough.
pub async fn probe(client: &reqwest::Client, url: &str, timeout: Duration) -> Probe {
    let t0 = Instant::now();
    let status = match client.get(url).timeout(timeout).send().await {
        Ok(r) => r.status().as_u16(),
        Err(_) => 0,
    };
    Probe {
        status,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    }
}

/// The HTTP client of a source: `verify_tls = false` accepts self-signed
/// certificates, like `curl -k`.
pub fn client(verify_tls: bool) -> reqwest::Client {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(!verify_tls)
        .build()
        .unwrap_or_default()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// `true` when the value of a tag says «yes». A tag without a good value says
/// «no»: a target with an `enabled_tag` that has no value is not asked.
fn truthy(v: Option<hmi_core::TagState>) -> bool {
    let Some(s) = v.filter(|s| s.quality == TagQuality::Good) else {
        return false;
    };
    match s.value {
        TagValue::Bool(b) => b,
        TagValue::Int(i) => i != 0,
        TagValue::Float(f) => f != 0.0,
        TagValue::Str(t) => matches!(t.trim(), "1" | "true" | "on"),
        _ => false,
    }
}

/// The URL to ask now: the text of `url_tag` if it has one, else `url`.
/// `None` = the target has no address, and it is not asked.
pub async fn url_of(t: &HttpProbeTarget, db: &TagDb) -> Option<String> {
    if let Some(tag) = &t.url_tag {
        if let Some(s) = db.get(tag).await {
            if let TagValue::Str(u) = s.value {
                let u = u.trim();
                if !u.is_empty() {
                    return Some(u.to_string());
                }
            }
        }
    }
    t.url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string)
}

/// Whether the target is to be asked now.
pub async fn enabled(t: &HttpProbeTarget, db: &TagDb) -> bool {
    match &t.enabled_tag {
        Some(tag) => truthy(db.get(tag).await),
        None => true,
    }
}

async fn write(db: &TagDb, tag: &Option<String>, value: TagValue) {
    if let Some(tag) = tag {
        db.ingest(tag.clone(), value, TagQuality::Good).await;
    }
}

/// Writes the result of a request in the output tags of the target.
pub async fn publish(t: &HttpProbeTarget, db: &TagDb, p: Probe) {
    write(db, &t.online_tag, TagValue::Bool(p.ok())).await;
    write(db, &t.http_status_tag, TagValue::Int(p.status as i64)).await;
    if p.ok() {
        write(db, &t.last_ok_tag, TagValue::Int(now_ms())).await;
        write(db, &t.response_ms_tag, TagValue::Int(p.elapsed_ms as i64)).await;
    }
}

/// A target that is not asked (disabled, or without an address): it is not
/// online, and there is no status.
pub async fn publish_idle(t: &HttpProbeTarget, db: &TagDb) {
    write(db, &t.online_tag, TagValue::Bool(false)).await;
    write(db, &t.http_status_tag, TagValue::Int(0)).await;
}

/// One round on one target: read enable and URL, ask, write the result.
pub async fn round(
    t: &HttpProbeTarget,
    db: &TagDb,
    client: &reqwest::Client,
    timeout: Duration,
) -> Option<Probe> {
    if !enabled(t, db).await {
        publish_idle(t, db).await;
        return None;
    }
    let Some(url) = url_of(t, db).await else {
        publish_idle(t, db).await;
        return None;
    };
    let p = probe(client, &url, timeout).await;
    publish(t, db, p).await;
    Some(p)
}

pub async fn run(cfg: HttpProbeConfig, db: Arc<TagDb>, cancel: CancellationToken) {
    info!(source = %cfg.id, targets = cfg.targets.len(), "HTTP probe source started");
    let client = client(cfg.verify_tls);
    let period = Duration::from_millis(cfg.poll_interval_ms.max(100));
    let timeout = Duration::from_millis(cfg.timeout_ms.clamp(100, 60_000));
    let mut tasks = tokio::task::JoinSet::new();
    for (i, t) in cfg.targets.into_iter().enumerate() {
        let (db, client, cancel, id) = (db.clone(), client.clone(), cancel.clone(), cfg.id.clone());
        tasks.spawn(async move {
            let mut ticker = tokio::time::interval(period);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut was_ok: Option<bool> = None;
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = ticker.tick() => {
                        let _m = hmi_core::prestazioni::Misura::nuova(format!("sorgente.http_probe.{id}"));
                        let ok = round(&t, &db, &client, timeout).await.map(|p| p.ok());
                        // A change of state goes in the log once, not at each request.
                        if ok.is_some() && ok != was_ok {
                            if ok == Some(true) {
                                info!(source = %id, target = i, "HTTP probe: the target answers");
                            } else {
                                warn!(source = %id, target = i, "HTTP probe: the target does not answer");
                            }
                        }
                        was_ok = ok;
                    }
                }
            }
        });
    }
    cancel.cancelled().await;
    tasks.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// A local HTTP server that answers each request with `status`; with
    /// `None` it accepts the connection and never answers.
    async fn server(status: Option<u16>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = l.accept().await else {
                    return;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf).await;
                    match status {
                        Some(code) => {
                            let r = format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            let _ = s.write_all(r.as_bytes()).await;
                        }
                        None => tokio::time::sleep(Duration::from_secs(30)).await,
                    }
                });
            }
        });
        format!("http://{addr}/")
    }

    fn target() -> HttpProbeTarget {
        HttpProbeTarget {
            online_tag: Some("d.online".into()),
            last_ok_tag: Some("d.last_ok".into()),
            response_ms_tag: Some("d.ms".into()),
            http_status_tag: Some("d.status".into()),
            ..Default::default()
        }
    }

    async fn value(db: &TagDb, id: &str) -> Option<TagValue> {
        db.get(id).await.map(|s| s.value)
    }

    const T: Duration = Duration::from_millis(500);

    #[tokio::test]
    async fn status_200_is_online() {
        let db = TagDb::new(64);
        let t = HttpProbeTarget {
            url: Some(server(Some(200)).await),
            ..target()
        };
        let p = round(&t, &db, &client(false), T).await.unwrap();
        assert!(p.ok());
        assert_eq!(value(&db, "d.online").await, Some(TagValue::Bool(true)));
        assert_eq!(value(&db, "d.status").await, Some(TagValue::Int(200)));
        assert!(matches!(value(&db, "d.last_ok").await, Some(TagValue::Int(ms)) if ms > 0));
        assert!(matches!(value(&db, "d.ms").await, Some(TagValue::Int(_))));
    }

    #[tokio::test]
    async fn status_500_is_not_online() {
        let db = TagDb::new(64);
        let t = HttpProbeTarget {
            url: Some(server(Some(500)).await),
            ..target()
        };
        round(&t, &db, &client(false), T).await.unwrap();
        assert_eq!(value(&db, "d.online").await, Some(TagValue::Bool(false)));
        assert_eq!(value(&db, "d.status").await, Some(TagValue::Int(500)));
        assert_eq!(value(&db, "d.last_ok").await, None);
    }

    #[tokio::test]
    async fn a_silent_device_times_out() {
        let db = TagDb::new(64);
        let t = HttpProbeTarget {
            url: Some(server(None).await),
            ..target()
        };
        let p = round(&t, &db, &client(false), Duration::from_millis(200))
            .await
            .unwrap();
        assert_eq!(p.status, 0);
        assert!(p.elapsed_ms < 2000, "the timeout stops the request");
        assert_eq!(value(&db, "d.online").await, Some(TagValue::Bool(false)));
    }

    #[tokio::test]
    async fn a_refused_connection_is_status_0() {
        let db = TagDb::new(64);
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        drop(l);
        let t = HttpProbeTarget {
            url: Some(url),
            ..target()
        };
        assert_eq!(round(&t, &db, &client(false), T).await.unwrap().status, 0);
    }

    #[tokio::test]
    async fn url_tag_wins_and_follows_its_changes() {
        let db = TagDb::new(64);
        let (ok, ko) = (server(Some(200)).await, server(Some(404)).await);
        let t = HttpProbeTarget {
            url: Some(ko.clone()),
            url_tag: Some("d.url".into()),
            ..target()
        };
        // No text in the tag: the fixed URL.
        assert_eq!(round(&t, &db, &client(false), T).await.unwrap().status, 404);
        db.ingest("d.url".into(), TagValue::Str(ok), TagQuality::Good)
            .await;
        assert_eq!(round(&t, &db, &client(false), T).await.unwrap().status, 200);
        db.ingest("d.url".into(), TagValue::Str(ko), TagQuality::Good)
            .await;
        assert_eq!(round(&t, &db, &client(false), T).await.unwrap().status, 404);
    }

    #[tokio::test]
    async fn a_disabled_target_is_not_asked() {
        let db = TagDb::new(64);
        let t = HttpProbeTarget {
            url: Some(server(Some(200)).await),
            enabled_tag: Some("d.enabled".into()),
            ..target()
        };
        // An enable tag without a value: not asked.
        assert_eq!(round(&t, &db, &client(false), T).await, None);
        assert_eq!(value(&db, "d.online").await, Some(TagValue::Bool(false)));
        db.ingest("d.enabled".into(), TagValue::Bool(true), TagQuality::Good)
            .await;
        assert!(round(&t, &db, &client(false), T).await.unwrap().ok());
        db.ingest("d.enabled".into(), TagValue::Bool(false), TagQuality::Good)
            .await;
        assert_eq!(round(&t, &db, &client(false), T).await, None);
        assert_eq!(value(&db, "d.status").await, Some(TagValue::Int(0)));
    }

    #[tokio::test]
    async fn a_target_without_address_is_idle() {
        let db = TagDb::new(64);
        assert_eq!(round(&target(), &db, &client(false), T).await, None);
        assert_eq!(value(&db, "d.online").await, Some(TagValue::Bool(false)));
    }
}
