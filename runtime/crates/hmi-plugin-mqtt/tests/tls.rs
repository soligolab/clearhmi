//! TLS of the MQTT client against a small TLS broker with a certificate from our
//! own CA. The broker only answers CONNECT: what matters is who gets that far.

use std::sync::Arc;
use std::time::Duration;

use hmi_core::pin_tls::ImprontaStore;
use hmi_core::project::MqttConfig;
use hmi_core::stato_sorgenti::StatoSorgenti;
use hmi_core::tag::{TagDb, TagWriteBus};
use rcgen::{BasicConstraints, Certificate, CertificateParams, DnType, IsCa, KeyPair};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

fn ca(name: &str) -> (Certificate, KeyPair) {
    // The runtime installs the provider at start-up (`runtime/src/main.rs`).
    let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    let key = KeyPair::generate().unwrap();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.distinguished_name.push(DnType::CommonName, name);
    (params.self_signed(&key).unwrap(), key)
}

/// A broker on 127.0.0.1 whose certificate is signed by `ca`. Each MQTT CONNECT
/// received inside TLS sends one message on the channel.
async fn broker(ca: &(Certificate, KeyPair)) -> (u16, mpsc::UnboundedReceiver<()>) {
    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(vec!["127.0.0.1".to_string()])
        .unwrap()
        .signed_by(&key, &ca.0, &ca.1)
        .unwrap();
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, tx) = (acceptor.clone(), tx.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut buf = [0u8; 4096];
                if !matches!(tls.read(&mut buf).await, Ok(n) if n > 0 && buf[0] == 0x10) {
                    return;
                }
                let _ = tls.write_all(&[0x20, 0x02, 0x00, 0x00]).await;
                let _ = tx.send(());
                while matches!(tls.read(&mut buf).await, Ok(n) if n > 0) {}
            });
        }
    });
    (port, rx)
}

/// Runs the source until the broker sees a CONNECT, or for two seconds.
async fn connects(
    port: u16,
    rx: &mut mpsc::UnboundedReceiver<()>,
    ca_pem: &str,
    spb: bool,
) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let ca_path = dir.path().join("ca.pem");
    std::fs::write(&ca_path, ca_pem).unwrap();
    let mut json = serde_json::json!({
        "id": "m", "host": "127.0.0.1", "port": port, "topics": [],
        "tls": { "enabled": true, "ca_cert_path": ca_path },
    });
    if spb {
        json["sparkplug"] = serde_json::json!({ "group_id": "g", "metrics": [] });
    }
    let cfg: MqttConfig = serde_json::from_value(json).unwrap();
    let cancel = CancellationToken::new();
    let task = tokio::spawn(hmi_plugin_mqtt::run(
        cfg,
        Arc::new(TagDb::new(16)),
        Arc::new(TagWriteBus::new()),
        cancel.clone(),
        Arc::new(ImprontaStore::new(dir.path().join("prints.json"))),
        Arc::new(StatoSorgenti::new()),
    ));
    let seen = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await;
    cancel.cancel();
    task.abort();
    seen.is_ok()
}

#[tokio::test]
async fn source_connects_with_the_right_ca() {
    let good = ca("good");
    let (port, mut rx) = broker(&good).await;
    assert!(connects(port, &mut rx, &good.0.pem(), false).await);
}

#[tokio::test]
async fn source_refuses_a_broker_of_another_ca() {
    let good = ca("good");
    let other = ca("other");
    let (port, mut rx) = broker(&good).await;
    assert!(!connects(port, &mut rx, &other.0.pem(), false).await);
}

#[tokio::test]
async fn sparkplug_source_uses_tls_too() {
    let good = ca("good");
    let (port, mut rx) = broker(&good).await;
    assert!(connects(port, &mut rx, &good.0.pem(), true).await);
}

#[tokio::test]
async fn sparkplug_source_refuses_a_broker_of_another_ca() {
    let good = ca("good");
    let other = ca("other");
    let (port, mut rx) = broker(&good).await;
    assert!(!connects(port, &mut rx, &other.0.pem(), true).await);
}

#[tokio::test]
async fn topic_browser_connects_with_the_right_ca() {
    let good = ca("good");
    let (port, mut rx) = broker(&good).await;
    let dir = tempfile::tempdir().unwrap();
    let ca_path = dir.path().join("ca.pem");
    std::fs::write(&ca_path, good.0.pem()).unwrap();
    hmi_plugin_mqtt::browse(hmi_plugin_mqtt::BrowseParams {
        host: "127.0.0.1".into(),
        port,
        client_id: "t".into(),
        username: None,
        password: None,
        tls_enabled: true,
        insecure_skip_verify: false,
        ca_cert_path: Some(ca_path.to_string_lossy().into_owned()),
        duration_secs: 1,
        certificati: Arc::new(ImprontaStore::new(dir.path().join("prints.json"))),
    })
    .await;
    assert!(rx.try_recv().is_ok());
}
