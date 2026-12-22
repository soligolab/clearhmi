//! T-28 — IDE Package Builder + SSH Device Deployer
//!
//! Endpoints (Admin only, port 7444):
//!   POST /api/build/package             — run scripts/package.sh, stream log
//!   GET  /api/build/packages            — list built tarballs in dist/
//!   POST /api/deploy/device             — SCP tarball + run install.sh via SSH
//!   GET  /api/build/container-packages  — list built container image archives in dist/
//!   POST /api/deploy/device-container   — SCP image+installer + run install-container.sh via SSH
//!   POST /api/deploy/device-container/manage — lifecycle on an already-installed
//!        container: status/start/stop/restart/enable/disable/restart-policy/uninstall,
//!        locally or over SSH

use axum::{
    body::Body,
    extract::{Json as EJson, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::{
    convert::Infallible,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::process::Command;
use tokio_stream::StreamExt;
use tracing::{error, info, warn};

use crate::router::AppState;

// ── Shared build lock ─────────────────────────────────────────────────────────

pub type BuildLock = Arc<Mutex<bool>>;

pub fn new_build_lock() -> BuildLock {
    Arc::new(Mutex::new(false))
}

// ── Helpers shared with deploy ────────────────────────────────────────────────

/// Mirror a progress/error line from a streaming build/deploy handler into the
/// app's main `tracing` logger (JSONL log files + Log viewer panel), not just
/// the ephemeral HTTP chunked stream the browser reads. `$target` must be a
/// literal — tracing callsites are cached as statics, so it can't be a
/// runtime value.
macro_rules! log_deploy_line {
    ($target:literal, $msg:expr) => {{
        let msg = $msg;
        if msg.starts_with("ERROR") {
            error!(target: $target, "{msg}");
        } else if msg.starts_with("WARN") {
            warn!(target: $target, "{msg}");
        } else {
            info!(target: $target, "{msg}");
        }
    }};
}

pub(crate) fn sshpass_available() -> bool {
    std::process::Command::new("which")
        .arg("sshpass")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Validate a remote path used in SSH commands.
/// Must be absolute, contain no `..` components, and consist only of
/// alphanumeric characters plus `-`, `_`, `.`, `/`.
/// This prevents shell injection when the path is interpolated into a
/// remote command string (e.g. `mkdir -p <dir> && tar xzf ... -C <dir>`).
pub(crate) fn validate_remote_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.contains("..")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
}

/// Resolve the repository root: current_dir() if scripts/package.sh exists there.
pub fn resolve_repo_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    if cwd.join("scripts/package.sh").exists() {
        Some(cwd)
    } else {
        None
    }
}

pub type RepoRoot = Arc<Option<PathBuf>>;

pub fn new_repo_root() -> RepoRoot {
    Arc::new(resolve_repo_root())
}

/// Q51: c'è il repo accanto al runtime? È il fatto da cui l'editor decide se
/// mostrare «Pacchetto runtime» e il deploy binario, che senza repo falliscono
/// sempre (`build_package` risponde 503, `list_packages` lista vuota — e una
/// lista vuota non si distingue da un `dist/` vuoto, per questo serve una
/// risposta a sé).
pub(crate) fn stato_build_json(repo: &Option<PathBuf>) -> serde_json::Value {
    serde_json::json!({ "repo": repo.is_some() })
}

/// `GET /api/build/stato` → `{ "repo": bool }`. Admin per posizione nel router.
pub async fn stato_build(State(s): State<AppState>) -> axum::Json<serde_json::Value> {
    axum::Json(stato_build_json(s.repo_root.as_ref()))
}

// ── POST /api/build/package ───────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct BuildRequest {
    #[serde(default)]
    pub no_rust: bool,
    #[serde(default)]
    pub no_spa: bool,
}

pub async fn build_package(State(s): State<AppState>, EJson(req): EJson<BuildRequest>) -> Response {
    let repo = match s.repo_root.as_ref() {
        Some(p) => p.clone(),
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "Build non disponibile: scripts/package.sh non trovato nella directory corrente.\n\
                 Esegui il runtime dalla radice del repository (./scripts/start_runtime.sh).",
            )
                .into_response();
        }
    };

    // Mutex: solo un build alla volta.
    {
        let mut running = s.build_running.lock().unwrap();
        if *running {
            return (StatusCode::CONFLICT, "Build già in corso.\n").into_response();
        }
        *running = true;
    }

    let (tx, rx) = tokio::sync::mpsc::channel::<String>(128);
    let lock = s.build_running.clone();

    tokio::spawn(async move {
        let send = |msg: &str| {
            let _ = tx.try_send(format!("{msg}\n"));
            log_deploy_line!("hmi_web::build", msg);
        };

        let script = repo.join("scripts/package.sh");
        let mut cmd = Command::new("bash");
        cmd.arg(script.as_os_str());
        if req.no_rust {
            cmd.arg("--no-rust");
        }
        if req.no_spa {
            cmd.arg("--no-spa");
        }
        // Merge stdout + stderr so both appear in the log stream.
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());
        cmd.current_dir(&repo);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                send(&format!(
                    "ERROR: impossibile avviare scripts/package.sh: {e}"
                ));
                *lock.lock().unwrap() = false;
                return;
            }
        };

        // Read stdout and stderr concurrently to avoid pipe deadlock.
        // cargo build writes heavily to stderr; draining them sequentially
        // would block once either pipe's OS buffer fills (~64 KB).
        use tokio::io::{AsyncBufReadExt, BufReader};
        let stderr = child.stderr.take();
        let stdout = child.stdout.take();
        let tx_err = tx.clone();
        let stderr_task = tokio::spawn(async move {
            if let Some(s) = stderr {
                let mut lines = BufReader::new(s).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = tx_err.try_send(format!("{line}\n"));
                }
            }
        });
        if let Some(s) = stdout {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                send(&line);
            }
        }
        let _ = stderr_task.await;

        match child.wait().await {
            Ok(status) if status.success() => send("DONE"),
            Ok(status) => send(&format!(
                "ERROR: package.sh terminato con codice {}",
                status.code().unwrap_or(-1)
            )),
            Err(e) => send(&format!("ERROR: wait fallito: {e}")),
        }

        *lock.lock().unwrap() = false;
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|line| Ok::<_, Infallible>(axum::body::Bytes::from(line)));

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from_stream(stream))
        .unwrap()
}

// ── GET /api/build/packages ───────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct PackageFile {
    pub name: String,
    pub size_bytes: u64,
    pub mtime_ms: u64,
}

pub async fn list_packages(State(s): State<AppState>) -> impl IntoResponse {
    let repo = match s.repo_root.as_ref() {
        Some(p) => p.clone(),
        None => return axum::Json(Vec::<PackageFile>::new()),
    };

    let dist = repo.join("dist");
    let mut files: Vec<PackageFile> = Vec::new();

    if let Ok(mut rd) = tokio::fs::read_dir(&dist).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if !name.ends_with(".tar.gz") {
                continue;
            }
            // Le immagini container (clearhmi-runtime-<versione>-<arch>-image.tar.gz,
            // per podman load) hanno un layout interno completamente diverso da
            // un pacchetto nativo (niente install.sh) — mischiarle in questa
            // lista ha fatto scegliere per sbaglio un'immagine per il deploy
            // via SSH nativo, che poi falliva cercando install.sh dentro un
            // archivio OCI. list_container_packages le elenca a parte.
            if parse_image_tarball(&name).is_some() {
                continue;
            }
            if let Ok(meta) = tokio::fs::metadata(&path).await {
                let mtime_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                files.push(PackageFile {
                    name,
                    size_bytes: meta.len(),
                    mtime_ms,
                });
            }
        }
    }

    // Sort by mtime descending (newest first).
    files.sort_by(|a, b| b.mtime_ms.cmp(&a.mtime_ms));
    axum::Json(files)
}

// ── GET /api/build/container-packages ─────────────────────────────────────────

/// Parse a container image archive name (`clearhmi-runtime-<version>-<arch>-image.tar.gz`)
/// into `(version, arch)`. Returns `None` for anything else in `dist/`
/// (native binary tarballs, the SPA archive itself, stray files...).
fn parse_image_tarball(name: &str) -> Option<(String, String)> {
    // `sws-runtime-…` until 2.28.0 (the rename of 20-12-2026).
    let rest = name
        .strip_prefix("clearhmi-runtime-")
        .or_else(|| name.strip_prefix("sws-runtime-"))?;
    for arch in ["aarch64-generic", "aarch64", "x86_64"] {
        if let Some(version) = rest.strip_suffix(&format!("-{arch}-image.tar.gz")) {
            return Some((version.to_string(), arch.to_string()));
        }
    }
    None
}

#[derive(Debug, Serialize)]
pub struct ContainerPackage {
    pub image_tarball: String,
    pub arch: String,
    pub version: String,
    pub size_bytes: u64,
    pub mtime_ms: u64,
}

pub async fn list_container_packages(State(s): State<AppState>) -> impl IntoResponse {
    let repo = match s.repo_root.as_ref() {
        Some(p) => p.clone(),
        None => return axum::Json(Vec::<ContainerPackage>::new()),
    };

    let dist = repo.join("dist");
    let mut out: Vec<ContainerPackage> = Vec::new();

    if let Ok(mut rd) = tokio::fs::read_dir(&dist).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let Some((version, arch)) = parse_image_tarball(&name) else {
                continue;
            };
            let Ok(meta) = tokio::fs::metadata(&path).await else {
                continue;
            };
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            out.push(ContainerPackage {
                image_tarball: name,
                arch,
                version,
                size_bytes: meta.len(),
                mtime_ms,
            });
        }
    }

    out.sort_by(|a, b| b.mtime_ms.cmp(&a.mtime_ms));
    axum::Json(out)
}

// ── POST /api/deploy/device ───────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct DeviceDeployRequest {
    /// Tarball file name (basename only, must exist in dist/).
    pub tarball: String,
    /// SSH hostname or IP.
    pub host: String,
    /// SSH port (default 22).
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    /// SSH username.
    pub user: String,
    /// SSH password (sent via sshpass if available).
    pub password: String,
    /// Remote working directory for the tarball + extraction.
    #[serde(default = "default_remote_dir")]
    pub remote_dir: String,
}

fn default_ssh_port() -> u16 {
    22
}
fn default_remote_dir() -> String {
    "/tmp/sws-deploy".to_string()
}

pub async fn deploy_device(
    State(s): State<AppState>,
    EJson(req): EJson<DeviceDeployRequest>,
) -> Response {
    let repo = match s.repo_root.as_ref() {
        Some(p) => p.clone(),
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "repo_root non disponibile\n",
            )
                .into_response();
        }
    };

    if let Err(m) = destinazione_ssh_sicura(&req.user, &req.host) {
        return (StatusCode::BAD_REQUEST, m).into_response();
    }
    // Validate remote_dir before accepting the request.
    if !validate_remote_path(&req.remote_dir) {
        return (StatusCode::BAD_REQUEST,
            "remote_dir non valido: deve essere un percorso assoluto senza '..' né caratteri speciali\n"
        ).into_response();
    }

    // Sanitize tarball name: only basename, must end with .tar.gz.
    let basename = PathBuf::from(&req.tarball)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    if !basename.ends_with(".tar.gz") || basename.is_empty() {
        return (StatusCode::BAD_REQUEST, "tarball non valido\n").into_response();
    }
    // Un'immagine container (per podman load) non ha install.sh — è per
    // /api/deploy/device-container, non per questo endpoint. list_packages
    // non la propone più, ma un client con una lista in cache o una richiesta
    // fatta a mano potrebbe ancora mandarla qui.
    if parse_image_tarball(&basename).is_some() {
        return (StatusCode::BAD_REQUEST,
            "questo è un'immagine container (per podman load), non un pacchetto nativo: usa il deploy container\n"
        ).into_response();
    }

    // Canonicalize to catch symlink escapes from dist/.
    let dist_dir = repo.join("dist");
    let tarball_path = dist_dir.join(&basename);
    if !tarball_path.exists() {
        return (
            StatusCode::NOT_FOUND,
            format!("tarball non trovato: dist/{basename}\n"),
        )
            .into_response();
    }
    let canon = match tarball_path.canonicalize() {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "tarball non trovato\n").into_response(),
    };
    let canon_dist = match dist_dir.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, "dist/ non trovata\n").into_response()
        }
    };
    if !canon.starts_with(&canon_dist) {
        return (StatusCode::BAD_REQUEST, "tarball fuori da dist/\n").into_response();
    }

    let (tx, rx) = tokio::sync::mpsc::channel::<String>(128);

    tokio::spawn(async move {
        let send = |msg: &str| {
            let _ = tx.try_send(format!("{msg}\n"));
            log_deploy_line!("hmi_web::deploy", msg);
        };

        let use_sshpass = sshpass_available();
        if !use_sshpass {
            send("WARN: sshpass non trovato — la password verrà ignorata. Assicurati che la chiave SSH sia preconfigurata.");
        }

        let host_str = format!("{}@{}", req.user, req.host);
        let port_str = req.port.to_string();
        let remote_tar = format!("{}/{}", req.remote_dir, basename);

        // Stem = nome senza .tar.gz (es. sws-0.1.0-dev-linux-x86_64)
        let stem = basename.trim_end_matches(".tar.gz");
        let remote_install = format!("{}/{}/install.sh", req.remote_dir, stem);

        // ── 1. Crea remote_dir ──────────────────────────────────────────────
        // Deve esistere PRIMA dello scp che segue, non solo prima dell'estrazione
        // (che lo ricreava via `mkdir -p` come parte del comando tar, troppo
        // tardi) — un device pulito senza mai un /tmp/sws-deploy preesistente
        // fa fallire lo scp con "No such file or directory" prima ancora di
        // arrivare all'estrazione. Stesso ordine già usato da deploy_device_container.
        send(&format!("==> mkdir -p {} sul device", req.remote_dir));
        let mkdir_ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                &format!("mkdir -p {}", req.remote_dir),
            ],
            &send,
        )
        .await;
        if !mkdir_ok {
            return;
        }

        // ── 2. SCP upload ─────────────────────────────────────────────────
        send(&format!(
            "==> SCP: {} → {}:{}",
            tarball_path.display(),
            host_str,
            remote_tar
        ));

        let scp_ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "scp",
            &[
                "-P",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                tarball_path.to_str().unwrap_or(""),
                &format!("{host_str}:{remote_tar}"),
            ],
            &send,
        )
        .await;
        if !scp_ok {
            return;
        }
        send("==> SCP completato");

        // ── 3. Estrai il tarball ──────────────────────────────────────────
        send("==> Estrazione tarball...");
        let extract_cmd = format!(
            "tar xzf {tar} -C {dir}",
            dir = req.remote_dir,
            tar = remote_tar
        );
        let ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                &extract_cmd,
            ],
            &send,
        )
        .await;
        if !ok {
            return;
        }

        // ── 4. Esegui install.sh ──────────────────────────────────────────
        // `sudo -S` legge la password da stdin invece di provare ad aprire un
        // prompt sul terminale — qui non ce n'è uno (è un comando remoto via
        // `ssh host cmd`, non una sessione interattiva), quindi un `sudo`
        // semplice fallisce sempre con "Authentication failed" dopo 3
        // tentativi a vuoto. La password SSH di sshpass autentica solo la
        // sessione SSH stessa: sudo sul lato remoto è un prompt separato che
        // richiede di nuovo la stessa password (stesso account Unix).
        send("==> Installazione (install.sh)...");
        let install_cmd = format!("chmod +x {remote_install} && sudo -S {remote_install}");
        let sudo_stdin = format!("{}\n", req.password);
        let ok = run_ssh_cmd_stdin(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                &install_cmd,
            ],
            Some(&sudo_stdin),
            &send,
        )
        .await;
        if !ok {
            return;
        }

        // ── 5. Health check ───────────────────────────────────────────────
        // Il TLS è opt-in (main.rs: si attiva solo se config/tls.crt esiste,
        // mai seminato da un primo install) — un device appena installato
        // parla HTTP semplice sulla stessa porta 7443, non HTTPS. Un device
        // su cui il maintainer ha già attivato TLS in un giro precedente
        // (persiste tra un upgrade e l'altro, dato che config/ non viene
        // toccato) parla invece HTTPS. Prova prima HTTPS (il caso più comune
        // dopo il primo giorno), poi HTTP come fallback, invece di assumere
        // uno dei due e fallire sempre nell'altro caso.
        send("==> Health check...");
        let hc_cmd = "sleep 3 && (curl -sk https://localhost:7443/health || curl -s http://localhost:7443/health)";
        let ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                hc_cmd,
            ],
            &send,
        )
        .await;
        if ok {
            send("==> Health check: OK");
        } else {
            send("WARN: health check non risponde — il servizio potrebbe ancora essere in avvio");
        }

        send("DONE");
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|line| Ok::<_, Infallible>(axum::body::Bytes::from(line)));

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from_stream(stream))
        .unwrap()
}

// ── POST /api/deploy/device-container ─────────────────────────────────────────

/// Sanitize a `dist/`-relative filename and resolve it to an absolute path,
/// rejecting anything that isn't a plain basename actually inside `dist/`
/// (symlink escapes included) — same checks `deploy_device` inlines for its
/// single tarball, factored out here because this handler needs it twice.
fn resolve_dist_file(repo: &std::path::Path, name: &str) -> Result<PathBuf, String> {
    let basename = PathBuf::from(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    if !basename.ends_with(".tar.gz") || basename.is_empty() {
        return Err(format!("nome file non valido: {name}"));
    }
    let dist_dir = repo.join("dist");
    let path = dist_dir.join(&basename);
    if !path.exists() {
        return Err(format!("file non trovato: dist/{basename}"));
    }
    let canon = path
        .canonicalize()
        .map_err(|_| "file non trovato".to_string())?;
    let canon_dist = dist_dir
        .canonicalize()
        .map_err(|_| "dist/ non trovata".to_string())?;
    if !canon.starts_with(&canon_dist) {
        return Err(format!("{basename} è fuori da dist/"));
    }
    Ok(path)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct DeviceContainerDeployRequest {
    /// Archivio immagine in `dist/` (solo basename). Obbligatorio **soltanto**
    /// in modalità archivio: dal registry non si copia niente e resta vuoto.
    /// La SPA non ha più un campo suo: dal 2026-07-30 sta dentro l'immagine
    /// (vedi Containerfile.aarch64/.x86_64). Un client più vecchio che manda
    /// ancora `www_tarball` non rompe niente — serde ignora i campi in più.
    #[serde(default)]
    pub image_tarball: String,
    /// `"registry"` o `"archive"`. Assente = si deduce dal resto, vedi
    /// `resolve_image_spec`: è così che un IDE più vecchio, che questo campo
    /// non lo manda, continua a installare dal proprio archivio.
    #[serde(default)]
    pub image_source: Option<String>,
    /// Riferimento del registry. Vuoto = lo compone l'installer sul dispositivo
    /// da `uname -m`: l'IDE non sa su che architettura sta installando.
    #[serde(default)]
    pub image_ref: String,
    /// Azzera i dati del dispositivo prima di installare (`--uninstall
    /// --purge`). Mai desumibile da altri campi e `false` per default: un
    /// default sbagliato qui cancella progetti su una macchina in servizio.
    #[serde(default)]
    pub clean_install: bool,
    pub host: String,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    pub user: String,
    pub password: String,
    #[serde(default = "default_remote_dir")]
    pub remote_dir: String,
    /// Override for install-container.sh's `--data` (device data directory).
    /// Empty string = let the script use its own default (`/data/user/hmi`,
    /// the Pixsys Yocto convention) — the right path differs per device
    /// model, see the IDE's brand-specific data-path presets.
    #[serde(default)]
    pub data_path: String,
    /// Installa anche OpenPLC Runtime (`--con-openplc`, 30-10-2026). `false`
    /// per default: è un'opzione, «non è detto che a tutti i clienti serva».
    #[serde(default)]
    pub con_openplc: bool,
}

/// Da dove arriva l'immagine sul dispositivo.
///
/// `Registry` con riferimento **vuoto** significa "decidilo tu": l'architettura
/// la deduce `install-container.sh` da `uname -m` sul dispositivo, che è l'unico
/// a saperla con certezza — dall'IDE si installa su macchine diverse da quella
/// di sviluppo.
///
/// Che sia un enum e non due `Option` incrociati non è estetica: garantisce per
/// costruzione che `--pull` e `--image` non finiscano mai nello stesso comando,
/// combinazione che l'installer rifiuta.
#[derive(Debug, PartialEq)]
enum ImageSpec {
    Archive(String),
    Registry(String),
}

/// Caratteri ammessi in un riferimento di registry. `:` e `@` servono per tag e
/// digest; tutto il resto è escluso perché il riferimento finisce interpolato in
/// un comando eseguito via SSH sul dispositivo, esattamente come `remote_dir`.
fn registry_ref_is_safe(r: &str) -> bool {
    !r.is_empty()
        && r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-'))
        // Un riferimento che inizia con `-` verrebbe scartato in SILENZIO
        // dall'installer, che lo scambierebbe per una flag e ripiegherebbe sul
        // default: si installerebbe un'immagine diversa da quella chiesta.
        && !r.starts_with('-')
}

/// Decide da dove prendere l'immagine, validando quel che serve.
///
/// `source` è `Option` e non ha un default a "registry" di proposito: un IDE
/// più vecchio manda solo `image_tarball` e nessuna sorgente, e interpretarlo
/// come "registry" gli farebbe ignorare in silenzio l'archivio che ha scelto,
/// scaricando dal registry un'immagine che nessuno ha chiesto.
fn resolve_image_spec(
    source: Option<&str>,
    image_tarball: &str,
    image_ref: &str,
) -> Result<ImageSpec, String> {
    let want_archive = match source {
        Some("archive") => true,
        Some("registry") => false,
        Some(other) => return Err(format!("sorgente immagine sconosciuta: {other}")),
        None => !image_tarball.is_empty(),
    };

    if want_archive {
        if image_tarball.is_empty() {
            return Err("sorgente 'archive' senza image_tarball".to_string());
        }
        return Ok(ImageSpec::Archive(image_tarball.to_string()));
    }

    if image_ref.is_empty() {
        return Ok(ImageSpec::Registry(String::new()));
    }
    if !registry_ref_is_safe(image_ref) {
        return Err(format!("riferimento immagine non valido: {image_ref}"));
    }
    Ok(ImageSpec::Registry(image_ref.to_string()))
}

/// Prefisso comune dei comandi remoti. Estratto perché le tre varianti
/// (installazione, pull-only, purge) non divergano nel tempo.
fn install_sh(remote_dir: &str) -> String {
    format!("cd {remote_dir} && chmod +x install-container.sh && ./install-container.sh")
}

/// Dopo un'installazione da archivio riuscita, l'archivio sul dispositivo non
/// serve più: `podman load` l'ha già messo nello storage (03-10-2026). Sul TC620
/// `/tmp` è un tmpfs, e i 155 MB dell'archivio restavano in **RAM** fino al
/// riavvio. Si toglie solo quel file — mai la cartella, che l'utente può aver
/// scelto altrove. `None` per il registry: lì non c'è archivio.
fn cmd_togli_archivio(remote_dir: &str, image: &ImageSpec) -> Option<String> {
    match image {
        ImageSpec::Archive(f) => Some(format!("cd {remote_dir} && rm -f -- {f}")),
        ImageSpec::Registry(_) => None,
    }
}

/// Build the remote `install-container.sh` invocation. Split out from
/// `deploy_device_container` so it's unit-testable without an actual SSH
/// round-trip — mirrors `resolve_dist_file`/`parse_image_tarball` above.
fn build_install_cmd(
    remote_dir: &str,
    image: &ImageSpec,
    data_path: &str,
    con_openplc: bool,
) -> String {
    let mut cmd = install_sh(remote_dir);
    match image {
        ImageSpec::Archive(f) => cmd.push_str(&format!(" --image {f}")),
        ImageSpec::Registry(r) if r.is_empty() => cmd.push_str(" --pull"),
        ImageSpec::Registry(r) => cmd.push_str(&format!(" --pull {r}")),
    }
    if !data_path.is_empty() {
        cmd.push_str(&format!(" --data {data_path}"));
    }
    if con_openplc {
        cmd.push_str(" --con-openplc");
    }
    cmd
}

/// Comando che procura l'immagine e basta, da eseguire **prima** di un purge.
///
/// `None` in modalità archivio: lì l'immagine è già stata copiata via scp, non
/// c'è niente da procurare e nessuna rete da cui dipendere.
fn build_pull_only_cmd(remote_dir: &str, image: &ImageSpec) -> Option<String> {
    match image {
        ImageSpec::Archive(_) => None,
        ImageSpec::Registry(r) => {
            let mut cmd = install_sh(remote_dir);
            cmd.push_str(" --pull-only");
            if !r.is_empty() {
                cmd.push_str(&format!(" {r}"));
            }
            Some(cmd)
        }
    }
}

/// Comando che azzera i dati del dispositivo.
///
/// **Deve ripetere `--data`.** L'installer fa `rm -rf "$DATA"` e `DATA` viene
/// dal parsing delle flag: senza ripetere il percorso scelto nel pannello, il
/// purge cancellerebbe il default `/data/user/hmi` lasciando intatti i dati veri
/// — cioè distruggerebbe i dati sbagliati e mancherebbe quelli giusti.
///
/// È un comando a sé e non un'opzione dell'installazione perché `--uninstall`
/// esce con `exit 0` e non prosegue mai.
fn build_purge_cmd(remote_dir: &str, data_path: &str) -> String {
    let mut cmd = install_sh(remote_dir);
    cmd.push_str(" --uninstall --purge");
    if !data_path.is_empty() {
        cmd.push_str(&format!(" --data {data_path}"));
    }
    cmd
}

/// Gli stessi nove file, **dentro il binario** (Q48, 2026-09-09).
///
/// `container_deploy_sources` li cerca nel repo, e il repo c'è solo quando
/// l'editor gira da un checkout (`resolve_repo_root`: cwd con
/// `scripts/package.sh`). Un editor installato come container — o da pacchetto,
/// o il servizio ospitato di Q44 — rispondeva «repo_root non disponibile» e il
/// deploy del container non esisteva. Con `include_str!` i file viaggiano col
/// binario e non possono divergere da quelli del repo: sono letteralmente gli
/// stessi byte al momento della compilazione. Il repo, quando c'è, ha ancora la
/// precedenza — così una modifica a un file di deploy si prova senza ricompilare.
const CONTAINER_DEPLOY_EMBEDDED: &[(&str, &str)] = &[
    (
        "install-container.sh",
        include_str!("../../../../deploy/container/install-container.sh"),
    ),
    (
        "clearhmi-runtime.container",
        include_str!("../../../../deploy/container/clearhmi-runtime.container"),
    ),
    (
        "clearhmi-lvgl-viewer.container",
        include_str!("../../../../deploy/container/clearhmi-lvgl-viewer.container"),
    ),
    // OpenPLC Runtime non ha più un file suo (30-10-2026): è un container
    // persistente che l'installer crea da sé con `--con-openplc`.
    // La fiducia del browser del pannello (26-10-2026): lo script che importa
    // il certificato nell'archivio NSS, e il guardiano che lo rifà a ogni
    // cambio. Hanno sostituito il passaggio del certificato del dispositivo,
    // ritirato perché la chiave su cui si reggeva è dichiarata un errore da
    // chi fa PixsysOS. Girano sull'host come `user`, senza privilegi.
    (
        "fiducia-browser.sh",
        include_str!("../../../../deploy/container/fiducia-browser.sh"),
    ),
    (
        "clearhmi-trust.path",
        include_str!("../../../../deploy/container/clearhmi-trust.path"),
    ),
    (
        "clearhmi-trust.service",
        include_str!("../../../../deploy/container/clearhmi-trust.service"),
    ),
    // Nemmeno la commutazione web/LVGL, dal 29-09-2026: la fa il runtime via
    // D-Bus (`display_target.rs`). `sws-display.path`, il suo `.service` e
    // `sws-display-apply.sh` non si spediscono più; l'installer li toglie dai
    // dispositivi che li hanno.
    // L'immagine di boot non ha più niente sull'host: dal 24-09-2026 la chiede
    // il runtime al launcher via D-Bus, da dentro il container
    // (`launcher_dbus.rs`). Le tre cose che stavano qui — `sws-boot-image.path`,
    // il suo `.service` e lo script con `busctl` — esistevano solo perché un
    // container non parla col bus di sistema; adesso il quadlet monta il socket
    // e il giro a file non serve più.
];

/// I file di `deploy/container/` che l'installer legge **dalla propria
/// directory**, e che quindi devono atterrare tutti nella stessa `remote_dir`.
///
/// L'elenco è duplicato: la fonte di verità sul dispositivo è
/// `install-container.sh` (righe 66-78), qui c'è la copia che dice cosa
/// spedire. `scripts/check_deploy_files.sh` tiene i due d'accordo e fallisce
/// se divergono.
///
/// Che una copia a mano si disallinei non è teoria: quando è nata la
/// commutazione web/LVGL (2026-08-28) i quattro file nuovi sono stati aggiunti
/// solo all'installer. Il deploy dall'IDE continuava a spedirne due, l'installer
/// non trovava gli altri e saltava quel pezzo con una NOTA — installazione
/// riuscita, dispositivo senza commutazione, nessun errore.
const CONTAINER_DEPLOY_FILES: &[&str] = &[
    "install-container.sh",
    "clearhmi-runtime.container",
    // Il viewer LVGL (Q25): lo avvia il runtime quando il progetto lo chiede.
    // La commutazione non spedisce più niente sull'host (29-09-2026).
    "clearhmi-lvgl-viewer.container",
    // La fiducia del browser: lo script e il guardiano che tengono allineato
    // l'archivio NSS col certificato del runtime (26-10-2026).
    "fiducia-browser.sh",
    "clearhmi-trust.path",
    "clearhmi-trust.service",
    // L'immagine di boot non manda più niente sul dispositivo: la chiede il
    // runtime al launcher via D-Bus dal container (24-09-2026).
];

/// I percorsi assoluti dei file da spedire, o il nome del primo che manca.
///
/// Separata dal gestore e pura per poter essere provata: finché l'elenco viveva
/// dentro il `tokio::spawn` del deploy non lo copriva nessun test, ed è il
/// motivo per cui il disallineamento è passato inosservato.
fn container_deploy_sources(repo: &std::path::Path) -> Result<Vec<std::path::PathBuf>, String> {
    let dir = repo.join("deploy/container");
    let mut out = Vec::with_capacity(CONTAINER_DEPLOY_FILES.len());
    for f in CONTAINER_DEPLOY_FILES {
        let p = dir.join(f);
        if !p.exists() {
            // Il nome del file che manca, non l'elenco intero: il messaggio
            // precedente li nominava tutti qualunque fosse l'assente, e
            // lasciava a chi legge il compito di cercare quale.
            return Err(format!("deploy/container/{f}"));
        }
        out.push(p);
    }
    Ok(out)
}

/// Scrive i file incorporati in `dir` e ne restituisce i percorsi, nello stesso
/// ordine di `CONTAINER_DEPLOY_FILES`. Gli `.sh` escono eseguibili: l'installer
/// viene lanciato sul dispositivo dopo un `chmod +x`, ma un file già giusto non
/// dipende da quel passo.
fn container_deploy_sources_incorporati(
    dir: &std::path::Path,
) -> Result<Vec<std::path::PathBuf>, String> {
    let mut out = Vec::with_capacity(CONTAINER_DEPLOY_FILES.len());
    for nome in CONTAINER_DEPLOY_FILES {
        let (_, testo) = CONTAINER_DEPLOY_EMBEDDED
            .iter()
            .find(|(n, _)| n == nome)
            .ok_or_else(|| format!("{nome} non è fra i file incorporati"))?;
        let p = dir.join(nome);
        std::fs::write(&p, testo).map_err(|e| format!("scrivo {}: {e}", p.display()))?;
        if nome.ends_with(".sh") {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        }
        out.push(p);
    }
    Ok(out)
}

/// Same shape as `deploy_device`, but installs the runtime **as a rootless
/// Podman container** instead of the native binary: ships the image archive
/// plus i file di `deploy/container/` elencati in `CONTAINER_DEPLOY_FILES`
/// (l'installer li legge dalla propria directory, quindi devono atterrare
/// tutti nella stessa `remote_dir`), then runs the installer over SSH —
/// **without `sudo`**, unlike the native-binary path, because rootless
/// Podman needs none.
///
/// Due sorgenti per l'immagine. Dal **registry** si copiano solo installer e
/// unit (pochi kB) e il dispositivo scarica i layer che gli mancano: è la
/// strada normale. Da **archivio** si copiano ~59 MB via scp: serve dove il
/// registry non si raggiunge, che in campo è il caso normale.
///
/// Con `clean_install` l'immagine viene procurata **prima** di cancellare i
/// dati (`--pull-only`), non dopo: altrimenti un pull fallito su un purge già
/// eseguito lascerebbe il dispositivo senza dati e senza runtime.
#[derive(Deserialize)]
pub struct DimenticaChiaveBody {
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
}

/// Un nome host che si può passare a `ssh-keygen -R` senza sorprese: niente
/// barre, spazi o trattino iniziale (un argomento che comincia per `-` verrebbe
/// letto come un'opzione). Copre nomi mDNS e IPv4; un IPv6 letterale no, ed è
/// dichiarato invece che scoperto.
pub(crate) fn host_sicuro(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && !h.starts_with('-')
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Un nome utente Unix che si può mettere davanti a `@host` in un argomento di
/// ssh/scp. Stesso principio di `host_sicuro`: la stringa `{user}@{host}` è un
/// argomento **posizionale** di ssh, e ssh legge le opzioni in ordine — un utente
/// che comincia per `-` (`-oProxyCommand=…`) verrebbe eseguito come opzione,
/// cioè come comando locale su QUESTA macchina, prima ancora di collegarsi.
///
/// Fino al 2026-09-09 nessuno dei quattro handler che fanno ssh lo controllava:
/// `host_sicuro` era applicato solo a `ssh-keygen -R`. Gli endpoint sono Admin,
/// ma in modalità senza utenti Admin è chiunque raggiunga la porta.
pub(crate) fn utente_sicuro(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 32
        && !u.starts_with('-')
        && u.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// `Err` con il messaggio da restituire al client se `user@host` non è sicuro.
pub(crate) fn destinazione_ssh_sicura(user: &str, host: &str) -> Result<(), &'static str> {
    if !utente_sicuro(user) {
        return Err("utente SSH non valido: solo lettere, numeri, punto, trattino e sottolineato, senza trattino iniziale\n");
    }
    if !host_sicuro(host) {
        return Err("host non valido: solo lettere, numeri, punto, trattino e sottolineato, senza trattino iniziale\n");
    }
    Ok(())
}

/// `POST /api/device/hostkey/forget` — toglie dal `known_hosts` di **questo PC**
/// le chiavi memorizzate per un dispositivo.
///
/// Esiste per il factory reset: il pannello rigenera le chiavi host e ogni
/// deploy successivo si ferma. La rimozione **non** è automatica e non deve
/// diventarlo: si arriva qui solo dopo che una persona ha letto l'avviso e ha
/// premuto il pulsante.
///
/// La scorciatoia sarebbe `StrictHostKeyChecking=no` (o peggio,
/// `UserKnownHostsFile=/dev/null`): spegnerebbe la protezione **per sempre e per
/// ogni host**. Fino al 2026-09-08 era proprio quello che facevamo — vedi il
/// commento accanto alle invocazioni ssh — ed era una falla, non una comodità:
/// con `no` una chiave cambiata lascia passare la connessione e in cambio
/// disabilita solo password e keyboard-interactive, **non** la chiave pubblica.
/// Su un dispositivo dove `ssh-copy-id` era già stato fatto, il deploy sarebbe
/// proseguito in silenzio verso una macchina di cui non avevamo verificato
/// l'identità. Il 2026-09-07 ci siamo accorti del problema solo perché il
/// factory reset aveva cancellato **anche** `authorized_keys`.
///
/// Questo endpoint invece la spegne una volta, per un host, su richiesta
/// esplicita di una persona — e lo scrive nell'audit.
///
/// Admin-only per posizione nel router.
pub async fn dimentica_chiave_host(
    State(s): State<AppState>,
    axum::Extension(user): axum::Extension<crate::router::AuthUser>,
    EJson(req): EJson<DimenticaChiaveBody>,
) -> Response {
    if !host_sicuro(&req.host) {
        return (
            StatusCode::BAD_REQUEST,
            format!("nome host non valido: «{}»\n", req.host),
        )
            .into_response();
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "HOME non impostata: non so dove sia il known_hosts\n",
        )
            .into_response();
    };
    let known = home.join(".ssh/known_hosts");
    if !known.exists() {
        return (
            StatusCode::NOT_FOUND,
            format!("{} non esiste: niente da dimenticare\n", known.display()),
        )
            .into_response();
    }

    // Le due forme in cui OpenSSH memorizza un host: nuda sulla porta 22, fra
    // parentesi quadre con la porta quando è un'altra.
    let mut bersagli = vec![req.host.clone()];
    if let Some(p) = req.port.filter(|p| *p != 22) {
        bersagli.push(format!("[{}]:{}", req.host, p));
    }

    let mut tolte: Vec<String> = Vec::new();
    for b in &bersagli {
        match Command::new("ssh-keygen")
            .arg("-f")
            .arg(&known)
            .arg("-R")
            .arg(b)
            .output()
            .await
        {
            Ok(o) if o.status.success() => {
                // `ssh-keygen -R` esce 0 anche quando non trova niente: la
                // differenza è nel testo, e serve per non dire «fatto» a vuoto.
                let testo = String::from_utf8_lossy(&o.stdout);
                if testo.contains("found") || testo.contains("updated") {
                    tolte.push(b.clone());
                }
            }
            Ok(o) => warn!(host = %b, "ssh-keygen -R fallito: {}",
                           String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("impossibile eseguire ssh-keygen: {e}\n"),
                )
                    .into_response();
            }
        }
    }

    s.audit.log(
        "device.hostkey_forget",
        Some(user.username),
        serde_json::json!({
            "host": req.host, "port": req.port, "tolte": tolte,
        }),
    );
    info!(host = %req.host, tolte = tolte.len(), "chiave host dimenticata su richiesta");

    axum::Json(serde_json::json!({
        "host": req.host,
        "tolte": tolte,
        "messaggio": if tolte.is_empty() {
            "nessuna chiave memorizzata per questo host: il blocco viene da altro".to_string()
        } else {
            format!("{} voce/i tolte da known_hosts (l'originale resta in known_hosts.old)",
                    tolte.len())
        },
    }))
    .into_response()
}

pub async fn deploy_device_container(
    State(s): State<AppState>,
    EJson(req): EJson<DeviceContainerDeployRequest>,
) -> Response {
    // Q48: il repo non è più un prerequisito. Serve solo per gli ARCHIVI in
    // dist/; i nove file di deploy, se il repo non c'è, escono dal binario.
    let repo: Option<PathBuf> = s.repo_root.as_ref().clone();

    if let Err(m) = destinazione_ssh_sicura(&req.user, &req.host) {
        return (StatusCode::BAD_REQUEST, m).into_response();
    }
    if !validate_remote_path(&req.remote_dir) {
        return (StatusCode::BAD_REQUEST,
            "remote_dir non valido: deve essere un percorso assoluto senza '..' né caratteri speciali\n"
        ).into_response();
    }
    if !req.data_path.is_empty() && !validate_remote_path(&req.data_path) {
        return (StatusCode::BAD_REQUEST,
            "data_path non valido: deve essere un percorso assoluto senza '..' né caratteri speciali\n"
        ).into_response();
    }

    let image_spec = match resolve_image_spec(
        req.image_source.as_deref(),
        &req.image_tarball,
        &req.image_ref,
    ) {
        Ok(spec) => spec,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}\n")).into_response(),
    };

    // L'archivio si risolve solo se serve davvero: con la sorgente registry
    // `dist/` può non esistere affatto, ed è il caso di chi installa senza aver
    // mai fatto una build.
    let image_path = match &image_spec {
        ImageSpec::Archive(name) => match repo.as_deref().ok_or_else(|| {
            "sorgente 'archivio' non disponibile: questo editor non gira da un checkout del repo, \
             quindi non ha una cartella dist/. Usa la sorgente 'registry'.".to_string()
        }).and_then(|r| resolve_dist_file(r, name)) {
            Ok(p) => Some(p),
            Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}\n")).into_response(),
        },
        ImageSpec::Registry(_) => None,
    };

    // La cartella temporanea vive fino alla fine del deploy: viene spostata nel
    // task qui sotto, altrimenti i file sparirebbero prima dello scp.
    let cartella_incorporati = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("cartella temporanea per i file di deploy: {e}\n"),
            )
                .into_response()
        }
    };
    let (deploy_srcs, origine_file) = match repo.as_deref() {
        Some(r) => match container_deploy_sources(r) {
            Ok(v) => (v, "dal repo"),
            Err(mancante) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("{mancante} mancante nel repo\n"),
                )
                    .into_response();
            }
        },
        None => match container_deploy_sources_incorporati(cartella_incorporati.path()) {
            Ok(v) => (v, "incorporati nel binario"),
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}\n")).into_response(),
        },
    };

    // Riga di riepilogo composta qui, dove i dati ci sono ancora tutti.
    let source_line = match &image_spec {
        ImageSpec::Archive(name) => format!("==> immagine: archivio {name}"),
        ImageSpec::Registry(r) if r.is_empty() => {
            "==> immagine: registry (latest-<arch>, l'architettura la decide il dispositivo)"
                .to_string()
        }
        ImageSpec::Registry(r) => format!("==> immagine: registry ({r})"),
    };

    let (tx, rx) = tokio::sync::mpsc::channel::<String>(128);

    tokio::spawn(async move {
        // Tiene viva la cartella dei file incorporati fino alla fine (vedi sopra).
        let _cartella_incorporati = cartella_incorporati;
        let send = |msg: &str| {
            let _ = tx.try_send(format!("{msg}\n"));
            log_deploy_line!("hmi_web::deploy_container", msg);
        };

        let use_sshpass = sshpass_available();
        if !use_sshpass {
            send("WARN: sshpass non trovato — la password verrà ignorata. Assicurati che la chiave SSH sia preconfigurata.");
        }

        let host_str = format!("{}@{}", req.user, req.host);
        let port_str = req.port.to_string();
        send(&source_line);
        send(&format!("==> file di deploy: {origine_file}"));

        // ── 1. Crea remote_dir ──────────────────────────────────────────────
        // A differenza di deploy_device (che scp-a dentro /tmp/..., quasi
        // sempre già presente), qui remote_dir deve esistere PRIMA di ognuno
        // dei tre scp che seguono, non solo prima dell'estrazione.
        send(&format!("==> mkdir -p {} sul device", req.remote_dir));
        let ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                &format!("mkdir -p {}", req.remote_dir),
            ],
            &send,
        )
        .await;
        if !ok {
            return;
        }

        // ── 2. SCP ─────────────────────────────────────────────────────────
        // Installer e unit sempre: l'installer legge la unit da una posizione
        // relativa a sé stesso, quindi devono atterrare nella stessa directory.
        // L'immagine solo dal percorso offline — dal registry se la procura il
        // dispositivo, ed è lì che si risparmiano i 59 MB.
        // La SPA non è fra questi in nessuno dei due casi: viaggia dentro
        // l'immagine dal 2026-07-30.
        let mut uploads: Vec<(&str, &std::path::Path)> = Vec::with_capacity(deploy_srcs.len() + 1);
        if let Some(p) = image_path.as_deref() {
            uploads.push(("immagine", p));
        }
        for p in &deploy_srcs {
            let nome = p.file_name().and_then(|s| s.to_str()).unwrap_or("file");
            uploads.push((nome, p.as_path()));
        }
        for (label, local) in uploads {
            send(&format!(
                "==> SCP {label}: {} → {}:{}",
                local.display(),
                host_str,
                req.remote_dir
            ));
            let ok = run_ssh_cmd(
                use_sshpass,
                &req.password,
                "scp",
                &[
                    "-P",
                    &port_str,
                    "-o",
                    "StrictHostKeyChecking=accept-new",
                    local.to_str().unwrap_or(""),
                    &format!("{host_str}:{}/", req.remote_dir),
                ],
                &send,
            )
            .await;
            if !ok {
                return;
            }
        }
        send("==> SCP completato");

        // ── 2-bis. Installazione pulita ────────────────────────────────────
        // L'ordine è: procura l'immagine, POI cancella. Al contrario, un pull
        // fallito dopo un purge già eseguito lascerebbe il dispositivo senza
        // dati e senza runtime — e senza rete non ci sarebbe modo di rimediare
        // da remoto. Dal percorso offline non serve: l'immagine è appena
        // arrivata via scp.
        if req.clean_install {
            if let Some(pull_cmd) = build_pull_only_cmd(&req.remote_dir, &image_spec) {
                send("==> Procuro l'immagine PRIMA di azzerare i dati...");
                let ok = run_ssh_cmd(
                    use_sshpass,
                    &req.password,
                    "ssh",
                    &[
                        "-p",
                        &port_str,
                        "-o",
                        "StrictHostKeyChecking=accept-new",
                        &host_str,
                        &pull_cmd,
                    ],
                    &send,
                )
                .await;
                if !ok {
                    send("ERROR: immagine non procurata. Nessun dato è stato cancellato e il runtime è intatto.");
                    return;
                }
            }

            let purged = if req.data_path.is_empty() {
                hmi_core::prodotto::host_data_dir()
            } else {
                &req.data_path
            };
            send(&format!("WARN: installazione pulita — azzero progetti, configurazione e storico in {purged}"));
            let purge_cmd = build_purge_cmd(&req.remote_dir, &req.data_path);
            let ok = run_ssh_cmd(
                use_sshpass,
                &req.password,
                "ssh",
                &[
                    "-p",
                    &port_str,
                    "-o",
                    "StrictHostKeyChecking=accept-new",
                    &host_str,
                    &purge_cmd,
                ],
                &send,
            )
            .await;
            if !ok {
                // Fermarsi e dichiarare lo stato reale: installare sopra una
                // directory dati in stato ignoto sarebbe peggio del fallimento.
                send(
                    "ERROR: azzeramento fallito. Il servizio è stato rimosso e i dati potrebbero \
                      essere cancellati solo in parte. Ripeti SENZA \"installazione pulita\" per \
                      rimettere in servizio il runtime.",
                );
                return;
            }
        }

        // ── 3. Esegui install-container.sh (NESSUN sudo: podman rootless) ──
        send(
            "==> Installazione (install-container.sh, podman rootless — nessun sudo richiesto)...",
        );
        let install_cmd = build_install_cmd(
            &req.remote_dir,
            &image_spec,
            &req.data_path,
            req.con_openplc,
        );
        let ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                &install_cmd,
            ],
            &send,
        )
        .await;
        if !ok {
            return;
        }

        // ── 4. Health check ─────────────────────────────────────────────────
        // Il container parte in HTTP finché non c'è un certificato TLS in
        // config/ (stesso motivo dell'HEALTHCHECK nel Containerfile) — ma se
        // config/ persiste da un giro precedente in cui il TLS era stato
        // attivato (upgrade su un volume/bind-mount esistente), il container
        // riparte in HTTPS. Prova entrambi invece di assumere solo HTTP.
        send("==> Health check...");
        let hc_cmd = "sleep 3 && (curl -sk https://localhost:7443/health || curl -fs http://localhost:7443/health)";
        let ok = run_ssh_cmd(
            use_sshpass,
            &req.password,
            "ssh",
            &[
                "-p",
                &port_str,
                "-o",
                "StrictHostKeyChecking=accept-new",
                &host_str,
                hc_cmd,
            ],
            &send,
        )
        .await;
        if ok {
            send("==> Health check: OK");
        } else {
            send("WARN: health check non risponde — il servizio potrebbe ancora essere in avvio");
        }

        if let Some(cmd) = cmd_togli_archivio(&req.remote_dir, &image_spec) {
            let tolto = run_ssh_cmd(
                use_sshpass,
                &req.password,
                "ssh",
                &[
                    "-p",
                    &port_str,
                    "-o",
                    "StrictHostKeyChecking=accept-new",
                    &host_str,
                    &cmd,
                ],
                &send,
            )
            .await;
            send(if tolto {
                "==> archivio tolto dal dispositivo (l'immagine è già caricata)"
            } else {
                "WARN: archivio non tolto dal dispositivo: resta nella cartella temporanea fino al riavvio"
            });
        }

        send("DONE");
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|line| Ok::<_, Infallible>(axum::body::Bytes::from(line)));

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from_stream(stream))
        .unwrap()
}

// ── POST /api/deploy/device-container/manage ───────────────────────────────────

/// The shell lines that find the units of the device, at the start of every
/// command of `build_manage_cmd`: `$N` is the runtime, `$V` its LVGL companion
/// (a unit of its own, part of the state of the device as much as the runtime).
///
/// The names are the ones `install-container.sh` writes: `clearhmi-*` since
/// 2.29.0, `sws-*` before (the rename of 20-12-2026). The IDE manages panels of
/// both, so the device says which one it has. Step B5 (2.31) removes the old ones.
const FIND_UNITS: &str =
    "Q=~/.config/containers/systemd; N=clearhmi-runtime; V=clearhmi-lvgl-viewer; \
     if [ ! -f $Q/$N.container ] && [ -f $Q/sws-runtime.container ]; \
     then N=sws-runtime; V=sws-lvgl-viewer; fi; ";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)] // Q9: payload solo-API, campi ignoti = 400
pub struct ContainerManageRequest {
    /// `true` = no SSH, run the command on the host running this backend
    /// process. The escape hatch for the situation that motivated this
    /// endpoint: a stray container on the dev machine itself, with no SSH
    /// server configured toward `localhost`.
    #[serde(default)]
    pub local: bool,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub password: String,
    /// "status" | "start" | "stop" | "restart" | "enable" | "disable"
    /// | "set_restart_policy" | "prune_images" | "uninstall".
    pub action: String,
    /// "always" | "on-failure" | "no" — only read for `set_restart_policy`.
    #[serde(default)]
    pub restart_policy: String,
    /// Also wipe the data directory — only read for `uninstall`.
    #[serde(default)]
    pub purge: bool,
    /// Data directory to wipe when `purge` is set. Empty = the installer's own
    /// default (`/data/user/hmi`), same convention as `effectiveDataPath()` on
    /// the frontend and `build_purge_cmd` above.
    #[serde(default)]
    pub data_path: String,
}

/// Restart policies accepted by `set_restart_policy`, matching systemd's
/// `Restart=` directive. A closed set — unlike `registry_ref_is_safe` above,
/// there's no need for a char-class validator when the whole domain is three
/// fixed strings.
fn restart_policy_is_safe(p: &str) -> bool {
    matches!(p, "always" | "on-failure" | "no")
}

/// Build the single shell command for a container lifecycle action. Pure and
/// unit-testable without SSH/processes, same shape as `build_install_cmd` /
/// `build_purge_cmd` above. Acts on the unit **already installed** on the
/// target (fixed name, see `CONTAINER_NAME`) — no `remote_dir` involved, unlike
/// `deploy_device_container`: this works even for a device set up in an
/// earlier session or by hand.
fn build_manage_cmd(
    action: &str,
    restart_policy: &str,
    purge: bool,
    data_path: &str,
) -> Result<String, String> {
    let cmd = match action {
        // NOTA: `systemctl --user is-enabled` risponde sempre "generated" per
        // una unit quadlet — è generata da zero a ogni daemon-reload/boot
        // dalla sezione [Install] del file .container, non da un unit file
        // persistente, quindi non ha uno stato enabled/disabled classico da
        // interrogare. Verificato dal vivo: dopo un `disable` la risposta di
        // `is-enabled` non cambia. L'unico segnale vero è la riga `WantedBy=`
        // nel file sorgente stesso — la stessa che `enable`/`disable` sotto
        // commentano/scommentano.
        // Lo status deve rispondere a «cosa c'è su questa macchina», non solo
        // a «come sta la unit che mi aspetto». Prima filtrava i container per
        // nome `sws-runtime`: sul dispositivo non mostrava il companion LVGL,
        // e su una macchina senza quel container stampava l'intestazione nuda
        // di `podman ps` — che si legge come «non funziona», non come
        // «non c'è niente». Segnalato dal maintainer il 2026-09-07.
        "status" => Ok(
            "echo '== service =='; systemctl --user status $N --no-pager -l || true; \
             echo; echo '== lvgl =='; \
             (test -f $Q/$V.container \
                && systemctl --user status $V --no-pager -l \
                || echo 'non installato'); \
             echo; echo '== boot =='; \
             (grep -q '^WantedBy=' $Q/$N.container 2>/dev/null \
                && echo 'abilitato' || echo 'disabilitato'); \
             echo; echo '== linger =='; loginctl show-user \"$USER\" --property=Linger || true; \
             echo; echo '== container =='; \
             (podman ps -a --filter name=sws --filter name=clearhmi | tail -n +2 | grep -q . \
                && podman ps -a --filter name=sws --filter name=clearhmi \
                || echo 'nessun container del runtime su questa macchina'); \
             echo; echo '== other-containers =='; \
             (podman ps -a --format '{{.Names}}  {{.Status}}' 2>/dev/null \
                | grep -vE '^(sws|clearhmi)' | grep . || echo 'nessuno'); \
             echo; echo '== images =='; \
             (podman images 2>/dev/null | grep -iE 'sws|clearhmi' | head -10 \
                || echo 'nessuna immagine del runtime')"
                .to_string(),
        ),
        "start" | "stop" | "restart" => Ok(format!("systemctl --user {action} $N")),
        // `systemctl --user enable/disable` è un no-op per una unit generata da
        // quadlet (vedi nota sopra): l'unico modo reale di cambiare l'avvio al
        // boot è commentare/scommentare `WantedBy=` nel file sorgente e far
        // rigenerare la unit con `daemon-reload` — stesso meccanismo di
        // `set_restart_policy` sotto. Non tocca lo stato corrente (nessun
        // `--now`): un `disable` non ferma il container in esecuzione.
        "enable" => Ok("sed -i 's/^#\\(WantedBy=.*\\)/\\1/' $Q/$N.container \
             && systemctl --user daemon-reload"
            .to_string()),
        "disable" => Ok("sed -i 's/^\\(WantedBy=.*\\)/#\\1/' $Q/$N.container \
             && systemctl --user daemon-reload"
            .to_string()),
        "set_restart_policy" => {
            if !restart_policy_is_safe(restart_policy) {
                return Err(format!("policy di restart non valida: {restart_policy}"));
            }
            Ok(format!(
                "sed -i \"s/^Restart=.*/Restart={restart_policy}/\" \
                 $Q/$N.container && systemctl --user daemon-reload"
            ))
        }
        // Rimuove ogni immagine non referenziata da un container (in esecuzione
        // o fermo) — non solo le `<none>` dangling: anche vecchie versioni
        // taggate (es. `2026.7.0-arm64-generic`) che nessun container usa più.
        // Nato da un device reale rimasto senza spazio con 18 immagini
        // accumulate in poche settimane, di cui una sola davvero in uso.
        "prune_images" => Ok("podman image prune -a -f".to_string()),
        "uninstall" => {
            let mut cmd = "systemctl --user disable --now $N 2>/dev/null || true; \
                 systemctl --user stop $V 2>/dev/null || true; \
                 rm -f \"${Q:?}/${N:?}.container\" \"${Q:?}/${V:?}.container\"; \
                 systemctl --user daemon-reload 2>/dev/null || true; \
                 podman rm -f $N $V >/dev/null 2>&1 || true"
                .to_string();
            if purge {
                // A panel not yet moved has its data in the folder before 2.29.
                let default = format!(
                    "{} {}",
                    hmi_core::prodotto::host_data_dir(),
                    hmi_core::prodotto::HOST_DATA_DIR_BEFORE
                );
                let data = if data_path.is_empty() {
                    default.as_str()
                } else {
                    data_path
                };
                if !data.split(' ').all(validate_remote_path) {
                    return Err(
                        "data_path non valido: deve essere un percorso assoluto senza '..' né caratteri speciali"
                            .to_string(),
                    );
                }
                cmd.push_str(&format!("; rm -rf {data}"));
            }
            Ok(cmd)
        }
        other => Err(format!("azione sconosciuta: {other}")),
    }?;
    // The images of the device have no unit name in the command.
    Ok(if action == "prune_images" {
        cmd
    } else {
        format!("{FIND_UNITS}{cmd}")
    })
}

/// Lifecycle actions (status/start/stop/restart/enable/disable/restart-policy/
/// uninstall) on an already-installed `sws-runtime` container — either locally
/// on this host (`local: true`) or over SSH, same streaming-response shape as
/// `deploy_device_container` above (one line per chunk, `DONE`/`ERROR:` markers
/// the frontend log viewer already knows how to color).
pub async fn manage_device_container(EJson(req): EJson<ContainerManageRequest>) -> Response {
    let cmd = match build_manage_cmd(&req.action, &req.restart_policy, req.purge, &req.data_path) {
        Ok(c) => c,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}\n")).into_response(),
    };
    if !req.local {
        if let Err(m) = destinazione_ssh_sicura(&req.user, &req.host) {
            return (StatusCode::BAD_REQUEST, m).into_response();
        }
    }

    let (tx, rx) = tokio::sync::mpsc::channel::<String>(128);

    tokio::spawn(async move {
        let send = |msg: &str| {
            let _ = tx.try_send(format!("{msg}\n"));
            log_deploy_line!("hmi_web::manage_container", msg);
        };

        // Il «dove» per esteso: uno status che non trova niente su questa
        // macchina e uno che non trova niente sul pannello si leggono uguali,
        // e la differenza è tutta lì.
        send(&format!(
            "==> azione: {} — {}",
            req.action,
            if req.local {
                "su QUESTA macchina (nessun SSH)".to_string()
            } else {
                format!("sul dispositivo {}@{}:{}", req.user, req.host, req.port)
            }
        ));

        let ok = if req.local {
            run_local_cmd(&cmd, &send).await
        } else {
            let use_sshpass = sshpass_available();
            if !use_sshpass {
                send("WARN: sshpass non trovato — la password verrà ignorata. Assicurati che la chiave SSH sia preconfigurata.");
            }
            let host_str = format!("{}@{}", req.user, req.host);
            let port_str = req.port.to_string();
            run_ssh_cmd(
                use_sshpass,
                &req.password,
                "ssh",
                &[
                    "-p",
                    &port_str,
                    "-o",
                    "StrictHostKeyChecking=accept-new",
                    &host_str,
                    &cmd,
                ],
                &send,
            )
            .await
        };

        send(if ok { "DONE" } else { "ERROR: azione fallita" });
    });

    let stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|line| Ok::<_, Infallible>(axum::body::Bytes::from(line)));

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from_stream(stream))
        .unwrap()
}

// ── SSH helper ────────────────────────────────────────────────────────────────

async fn run_ssh_cmd(
    use_sshpass: bool,
    password: &str,
    prog: &str,
    args: &[&str],
    send: &impl Fn(&str),
) -> bool {
    run_ssh_cmd_stdin(use_sshpass, password, prog, args, None, send).await
}

/// Same as `run_ssh_cmd`, but when `stdin_data` is `Some`, pipes it to the
/// spawned process's stdin (then closes it, signalling EOF) before draining
/// output. Used by the install step in `deploy_device` to feed `sudo -S` a
/// password non-interactively: a remote `ssh host cmd` has no terminal for
/// `sudo` to prompt on, and the SSH login password (consumed by sshpass)
/// only authenticates the SSH session itself — the separate sudo prompt on
/// the remote end needs the same password fed some other way.
/// Le righe con cui OpenSSH dice «la chiave host non è quella che mi aspettavo».
/// Sono due perché arrivano in coppia o da sole a seconda della versione e del
/// motivo: l'urlo in maiuscolo quando la chiave è cambiata, la riga secca
/// quando la verifica fallisce e basta.
fn e_chiave_host_cambiata(line: &str) -> bool {
    line.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")
        || line.contains("Host key verification failed")
}

pub(crate) async fn run_ssh_cmd_stdin(
    use_sshpass: bool,
    password: &str,
    prog: &str,
    args: &[&str],
    stdin_data: Option<&str>,
    send: &impl Fn(&str),
) -> bool {
    // ── perché `StrictHostKeyChecking=accept-new` e non `no` (2026-09-08) ──────
    //
    // `accept-new` accetta e memorizza la chiave di un dispositivo mai visto —
    // il primo deploy non chiede niente a nessuno — ma **rifiuta** un host la cui
    // chiave è CAMBIATA. È la differenza che conta, ed è documentata in
    // ssh_config(5): con `no` una chiave cambiata «allow connections to proceed,
    // subject to some restrictions», e quelle restrizioni sono password e
    // keyboard-interactive — la CHIAVE PUBBLICA continua a funzionare.
    //
    // Tradotto: fino al 2026-09-08, su un dispositivo dove `ssh-copy-id` era già
    // stato fatto, un deploy verso un host che aveva cambiato identità sarebbe
    // passato IN SILENZIO. Il 2026-09-07 ce ne siamo accorti solo perché il
    // factory reset aveva cancellato anche `authorized_keys` e quindi non
    // restava nessun metodo di autenticazione.
    //
    // Ora il rifiuto è netto, `e_chiave_host_cambiata` lo riconosce («Host key
    // verification failed») e la UI offre il pulsante che chiama
    // `dimentica_chiave_host`. La chiave non si toglie mai da sola: la decisione
    // resta di chi guarda lo schermo. Vedi `docs/HOWTO.md` §9.
    //
    // ConnectTimeout copre l'host irraggiungibile in entrambi i casi. BatchMode=yes
    // va aggiunto SOLO quando non usiamo sshpass: forza ssh/scp a fallire subito
    // invece di restare appesi in un prompt interattivo (password o
    // keyboard-interactive) che qui non può mai ricevere risposta — questo
    // processo backend non ha un terminale né un DISPLAY funzionante per
    // ssh-askpass. Con sshpass invece serve che ssh TENTI l'auth a password
    // (è quello che sshpass intercetta), quindi BatchMode=yes andrebbe a
    // rompere proprio il meccanismo che dovrebbe abilitare.
    let mut cmd = if use_sshpass {
        // `-e` legge la password da SSHPASS nell'ambiente, non da argv. Con `-p`
        // la password compariva in chiaro in `ps aux` e in /proc/<pid>/cmdline
        // per tutta la durata di scp/ssh, leggibile da QUALUNQUE utente locale
        // della macchina dell'editor. L'ambiente di un processo lo legge solo
        // lo stesso uid (o root). Trovato nella revisione del 2026-09-09.
        let mut full_args = vec!["-e", prog, "-o", "ConnectTimeout=10"];
        full_args.extend_from_slice(args);
        let mut c = Command::new("sshpass");
        c.args(&full_args);
        c.env("SSHPASS", password);
        c
    } else {
        let mut full_args = vec!["-o", "BatchMode=yes", "-o", "ConnectTimeout=10"];
        full_args.extend_from_slice(args);
        let mut c = Command::new(prog);
        c.args(&full_args);
        c
    };

    // Prima catturavamo solo lo stato di uscita: stdout/stderr di ssh/scp (e
    // dell'eventuale comando remoto, tipo l'output di install-container.sh)
    // finivano ereditati dallo stdio del processo backend — invisibili sia
    // nello stream della UI sia nei log. Un "exit 1" da solo non dice nulla
    // di utile: catturiamo e inoltriamo ogni riga, così l'errore vero (quello
    // stampato sul device) arriva nel log come tutto il resto.
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    if stdin_data.is_some() {
        cmd.stdin(std::process::Stdio::piped());
    }
    // La sonda (`sonda.rs`) avvolge questa chiamata in un `tokio::time::timeout`:
    // se scade, il future viene lasciato cadere e senza questo flag l'ssh
    // resterebbe vivo, orfano, fino al proprio ConnectTimeout o per sempre se
    // il comando remoto è bloccato. Per i gestori streaming, che girano in
    // `tokio::spawn` fino alla fine, non cambia niente.
    cmd.kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            send(&format!("ERROR: impossibile eseguire {prog}: {e}"));
            return false;
        }
    };

    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            // Errori qui (es. il processo remoto è già morto) si vedranno
            // comunque nell'exit code / stderr più sotto — non serve gestirli
            // a parte. `drop(stdin)` chiude il descrittore: è l'EOF che segnala
            // a `sudo -S` che la password è finita.
            let _ = stdin.write_all(data.as_bytes()).await;
            drop(stdin);
        }
    }

    use tokio::io::{AsyncBufReadExt, BufReader};
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let drain_stdout = async {
        if let Some(s) = stdout {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                send(&format!("    {line}"));
            }
        }
    };
    // Dopo un factory reset il dispositivo rigenera le proprie chiavi host e
    // ssh si ferma: quella memorizzata non combacia più. È indistinguibile da
    // un attacco — ssh fa bene a fermarsi — ma il deploy finiva con un «exit
    // 255» che non dice cosa fare, con la riga utile sepolta quindici righe
    // più su. Qui il caso si riconosce e si dichiara.
    let chiave_host_cambiata = std::sync::atomic::AtomicBool::new(false);
    let drain_stderr = async {
        if let Some(s) = stderr {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if e_chiave_host_cambiata(&line) {
                    chiave_host_cambiata.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                send(&format!("    {line}"));
            }
        }
    };
    // Concorrenti, non in sequenza: altrimenti se il comando scrive tanto su
    // uno dei due flussi mentre drieniamo solo l'altro, il buffer del pipe
    // (~64KB) si riempie e il processo resta bloccato in scrittura.
    tokio::join!(drain_stdout, drain_stderr);

    match child.wait().await {
        Ok(s) if s.success() => true,
        Ok(s) => {
            send(&format!(
                "ERROR: {} fallito (exit {})",
                prog,
                s.code().unwrap_or(-1)
            ));
            if chiave_host_cambiata.load(std::sync::atomic::Ordering::Relaxed) {
                send("ERROR: la chiave host del dispositivo non combacia con quella memorizzata su questo PC. Succede a ogni factory reset o reinstallazione: il dispositivo se ne genera di nuove. Se hai appena resettato tu il pannello è questo; altrimenti fermati e verifica di stare parlando con la macchina giusta.");
                // Riga a macchina: la UI ci attacca il pulsante che toglie la
                // vecchia chiave. Il gesto resta dell'operatore — cancellarla
                // da soli spegnerebbe per sempre la protezione che ci ha fermati.
                send("AZIONE: chiave-host-cambiata");
            }
            false
        }
        Err(e) => {
            send(&format!("ERROR: impossibile attendere {prog}: {e}"));
            false
        }
    }
}

// ── Local execution helper ──────────────────────────────────────────────────────

/// Same shape as `run_ssh_cmd` above (drains stdout/stderr concurrently, streams
/// each line via `send`, returns whether the command exited 0) but runs the
/// command **on this host**, no SSH — the local half of manage/uninstall
/// actions. Mirrors the streaming pattern `build_package` already uses for
/// local process output (concurrent stdout/stderr drain, not a buffering
/// `.output()` that would withhold all feedback until the command finishes).
async fn run_local_cmd(cmd: &str, send: &impl Fn(&str)) -> bool {
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd);
    c.stdout(std::process::Stdio::piped());
    c.stderr(std::process::Stdio::piped());

    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => {
            send(&format!("ERROR: impossibile eseguire il comando: {e}"));
            return false;
        }
    };

    use tokio::io::{AsyncBufReadExt, BufReader};
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let drain_stdout = async {
        if let Some(s) = stdout {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                send(&format!("    {line}"));
            }
        }
    };
    let drain_stderr = async {
        if let Some(s) = stderr {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                send(&format!("    {line}"));
            }
        }
    };
    tokio::join!(drain_stdout, drain_stderr);

    match child.wait().await {
        Ok(s) if s.success() => true,
        Ok(s) => {
            send(&format!(
                "ERROR: comando fallito (exit {})",
                s.code().unwrap_or(-1)
            ));
            false
        }
        Err(e) => {
            send(&format!("ERROR: impossibile attendere il comando: {e}"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    /// L'elenco dei file spediti deve contenere **tutto** ciò che l'installer
    /// legge dalla propria directory.
    ///
    /// È il test che mancava: quando è nata la commutazione web/LVGL i quattro
    /// file nuovi sono stati aggiunti solo a `install-container.sh`, il deploy
    /// dall'IDE ha continuato a spedirne due, e il dispositivo si installava
    /// senza commutazione — senza un errore, solo una NOTA nell'installer.
    #[test]
    fn lelenco_copre_tutto_cio_che_linstaller_legge() {
        // La fonte di verità è lo script: si legge da lì invece di ripetere
        // l'elenco, altrimenti questo test verificherebbe una copia contro
        // un'altra copia e passerebbe anche disallineate entrambe.
        let script = include_str!("../../../../deploy/container/install-container.sh");
        let mut attesi: Vec<String> = Vec::new();
        for riga in script.lines() {
            // Forma `"$SRC_DIR/<nome>"`.
            if let Some(r) = riga.split("$SRC_DIR/").nth(1) {
                if let Some(nome) = r.split('"').next() {
                    if !nome.is_empty() && !nome.contains('$') {
                        attesi.push(nome.to_string());
                    }
                }
            }
        }
        // Dal 29-09-2026 l'installer legge due file soli: il quadlet del runtime e
        // quello del viewer. La commutazione web/LVGL non ha più pezzi sull'host
        // (i nomi vecchi sono in `DISPLAY_UNITS_VECCHIE`, ma solo per toglierli).
        assert!(
            attesi.len() >= 2 && attesi.contains(&"clearhmi-runtime.container".to_string()),
            "estratti solo {} nomi da install-container.sh: l'estrazione non funziona più, \
             non è che lo script ne legga meno. Nomi: {attesi:?}",
            attesi.len()
        );
        for nome in &attesi {
            assert!(
                CONTAINER_DEPLOY_FILES.contains(&nome.as_str()),
                "install-container.sh legge '{nome}' ma il deploy non lo spedisce: \
                 sul dispositivo mancherebbe, e l'installer lo salterebbe in silenzio"
            );
        }
    }

    /// Un file mancante dal repo va nominato: il messaggio precedente li
    /// elencava tutti qualunque fosse l'assente.
    #[test]
    fn un_file_mancante_viene_nominato() {
        let vuota = tempfile::tempdir().expect("tempdir");
        match container_deploy_sources(vuota.path()) {
            Err(e) => assert!(
                e.contains(CONTAINER_DEPLOY_FILES[0]),
                "atteso il nome del file, ottenuto: {e}"
            ),
            Ok(_) => panic!("una directory vuota non può risolvere i sorgenti"),
        }
    }

    /// Q51: il fatto è uno solo e binario; l'editor ci costruisce sopra la
    /// differenza fra «sviluppatore» e «utente».
    #[test]
    fn q51_stato_build_dice_se_il_repo_c_e() {
        assert_eq!(
            stato_build_json(&None),
            serde_json::json!({ "repo": false })
        );
        assert_eq!(
            stato_build_json(&Some(PathBuf::from("/x"))),
            serde_json::json!({ "repo": true })
        );
    }

    /// Q48: i file incorporati sono ESATTAMENTE quelli del repo — `include_str!`
    /// lo garantisce a compilazione, ma l'elenco dei nomi è scritto due volte e
    /// una svista lì passerebbe.
    #[test]
    fn i_file_incorporati_sono_quelli_dell_elenco_e_identici_al_repo() {
        let nomi: Vec<&str> = CONTAINER_DEPLOY_EMBEDDED.iter().map(|(n, _)| *n).collect();
        assert_eq!(nomi, CONTAINER_DEPLOY_FILES.to_vec());
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        for (nome, testo) in CONTAINER_DEPLOY_EMBEDDED {
            let dal_repo =
                std::fs::read_to_string(repo.join("deploy/container").join(nome)).unwrap();
            assert_eq!(&dal_repo, testo, "{nome} incorporato diverge dal repo");
        }
    }

    #[test]
    fn i_file_incorporati_si_materializzano_e_gli_sh_sono_eseguibili() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let out = container_deploy_sources_incorporati(d.path()).unwrap();
        assert_eq!(out.len(), CONTAINER_DEPLOY_FILES.len());
        for p in &out {
            assert!(p.exists());
            if p.extension().and_then(|e| e.to_str()) == Some("sh") {
                assert!(
                    std::fs::metadata(p).unwrap().permissions().mode() & 0o111 != 0,
                    "{} non eseguibile",
                    p.display()
                );
            }
        }
    }

    /// Sul repo vero devono esserci tutti.
    #[test]
    fn nel_repo_i_file_ci_sono_tutti() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let srcs =
            container_deploy_sources(&repo).expect("i file di deploy devono esistere nel repo");
        assert_eq!(srcs.len(), CONTAINER_DEPLOY_FILES.len());
    }

    use super::*;

    #[test]
    fn parse_image_tarball_extracts_version_and_arch() {
        // CalVer, la forma reale dalla release 2026.7.0 in poi.
        assert_eq!(
            parse_image_tarball("clearhmi-runtime-2026.7.0-aarch64-image.tar.gz"),
            Some(("2026.7.0".to_string(), "aarch64".to_string())),
        );
        // Versione con suffisso di pre-release: era la forma prima di 2026.7.0
        // e resta il caso interessante, perché contiene trattini come il resto
        // del nome.
        assert_eq!(
            parse_image_tarball("sws-runtime-0.1.0-dev-x86_64-image.tar.gz"),
            Some(("0.1.0-dev".to_string(), "x86_64".to_string())),
        );
        assert_eq!(
            parse_image_tarball("sws-runtime-1.2.3-aarch64-image.tar.gz"),
            Some(("1.2.3".to_string(), "aarch64".to_string())),
        );
    }

    #[test]
    fn parse_image_tarball_distinguishes_generic_from_sdk_aarch64() {
        // Il percorso generico (senza SDK Pixsys, scripts/build_container_
        // aarch64_generic.sh) non deve confondersi con quello Pixsys-tuned:
        // stesso target architetturale, garanzie diverse.
        assert_eq!(
            parse_image_tarball("sws-runtime-2026.7.0-aarch64-generic-image.tar.gz"),
            Some(("2026.7.0".to_string(), "aarch64-generic".to_string())),
        );
        assert_eq!(
            parse_image_tarball("clearhmi-runtime-2026.7.0-aarch64-image.tar.gz"),
            Some(("2026.7.0".to_string(), "aarch64".to_string())),
        );
    }

    #[test]
    fn parse_image_tarball_rejects_unrelated_files() {
        assert_eq!(parse_image_tarball("sws-www-0.1.0-dev.tar.gz"), None);
        assert_eq!(
            parse_image_tarball("sws-0.1.0-dev-linux-x86_64.tar.gz"),
            None
        );
        assert_eq!(parse_image_tarball("random-file.tar.gz"), None);
        // arch presente ma senza il suffisso -image: non è un'immagine container.
        assert_eq!(
            parse_image_tarball("sws-runtime-0.1.0-dev-x86_64.tar.gz"),
            None
        );
    }

    #[test]
    fn validate_remote_path_accepts_absolute_clean_paths() {
        assert!(validate_remote_path("/tmp/sws-deploy"));
        assert!(validate_remote_path("/data/user/hmi"));
    }

    #[test]
    fn validate_remote_path_rejects_relative_traversal_and_shell_metacharacters() {
        assert!(!validate_remote_path("relative/dir"));
        assert!(!validate_remote_path("/tmp/../etc"));
        assert!(!validate_remote_path("/tmp/foo; rm -rf /"));
        assert!(!validate_remote_path("/tmp/$(whoami)"));
    }

    fn archive(f: &str) -> ImageSpec {
        ImageSpec::Archive(f.to_string())
    }
    fn registry(r: &str) -> ImageSpec {
        ImageSpec::Registry(r.to_string())
    }

    /// Il percorso offline è già stato collaudato su un dispositivo vero: la
    /// stringa che produce non deve cambiare di un carattere.
    #[test]
    fn build_install_cmd_omits_data_flag_when_empty() {
        let cmd = build_install_cmd("/tmp/sws-deploy", &archive("img.tar.gz"), "", false);
        assert_eq!(
            cmd,
            "cd /tmp/sws-deploy && chmod +x install-container.sh && \
             ./install-container.sh --image img.tar.gz"
        );
    }

    /// La SPA sta dentro l'immagine dal 2026-07-30: il comando remoto non deve
    /// più passare `--www`, che l'installer ora rifiuta con un errore esplicito.
    #[test]
    fn build_install_cmd_never_passes_www() {
        let cmd = build_install_cmd(
            "/tmp/sws-deploy",
            &archive("img.tar.gz"),
            "/opt/hmi-data",
            false,
        );
        assert!(!cmd.contains("--www"), "comando inatteso: {cmd}");
    }

    #[test]
    fn build_install_cmd_appends_data_flag_when_present() {
        let cmd = build_install_cmd(
            "/tmp/sws-deploy",
            &archive("img.tar.gz"),
            "/opt/hmi-data",
            false,
        );
        assert_eq!(
            cmd,
            "cd /tmp/sws-deploy && chmod +x install-container.sh && \
             ./install-container.sh --image img.tar.gz --data /opt/hmi-data"
        );
    }

    /// Senza riferimento il tag lo compone il dispositivo da `uname -m`: il
    /// comando deve dire `--pull` e basta, non inventare un'architettura.
    #[test]
    fn build_install_cmd_registry_senza_riferimento() {
        let cmd = build_install_cmd("/tmp/sws-deploy", &registry(""), "", false);
        assert_eq!(
            cmd,
            "cd /tmp/sws-deploy && chmod +x install-container.sh && \
             ./install-container.sh --pull"
        );
    }

    #[test]
    fn build_install_cmd_registry_con_riferimento_e_data() {
        let cmd = build_install_cmd(
            "/tmp/sws-deploy",
            &registry("ghcr.io/soligolab/sws-runtime:2026.7.0-amd64"),
            "/opt/hmi-data",
            false,
        );
        assert_eq!(
            cmd,
            "cd /tmp/sws-deploy && chmod +x install-container.sh && \
             ./install-container.sh --pull ghcr.io/soligolab/sws-runtime:2026.7.0-amd64 \
             --data /opt/hmi-data"
        );
    }

    /// OpenPLC è un'opzione: la flag c'è solo se chiesta, e dopo `--data`.
    #[test]
    fn build_install_cmd_openplc_solo_se_chiesto() {
        let senza = build_install_cmd("/tmp/d", &registry(""), "/data/user/hmi", false);
        assert!(!senza.contains("openplc"));
        let con = build_install_cmd("/tmp/d", &registry(""), "/data/user/hmi", true);
        assert!(
            con.ends_with("--data /data/user/hmi --con-openplc"),
            "{con}"
        );
    }

    /// L'installer rifiuta `--pull` e `--image` insieme: l'enum deve renderlo
    /// impossibile, non solo improbabile.
    #[test]
    fn build_install_cmd_non_mescola_mai_pull_e_image() {
        for spec in [archive("img.tar.gz"), registry(""), registry("reg:tag")] {
            let cmd = build_install_cmd("/tmp/d", &spec, "/data/user/hmi", false);
            assert!(
                !(cmd.contains("--pull") && cmd.contains("--image")),
                "comando con entrambe le flag: {cmd}"
            );
        }
    }

    /// Il test che protegge dal cancellare la directory sbagliata: senza
    /// `--data`, il purge azzererebbe il default invece del percorso scelto.
    #[test]
    fn build_purge_cmd_porta_lo_stesso_data() {
        let cmd = build_purge_cmd("/tmp/sws-deploy", "/opt/hmi-data");
        assert_eq!(
            cmd,
            "cd /tmp/sws-deploy && chmod +x install-container.sh && \
             ./install-container.sh --uninstall --purge --data /opt/hmi-data"
        );
    }

    #[test]
    fn build_purge_cmd_omette_data_se_vuoto_ma_purga_sempre() {
        let cmd = build_purge_cmd("/tmp/sws-deploy", "");
        assert!(
            cmd.ends_with("--uninstall --purge"),
            "comando inatteso: {cmd}"
        );
        assert!(!cmd.contains("--data"));
    }

    /// In modalità archivio l'immagine è già sul dispositivo: non c'è niente da
    /// procurare, quindi nessun comando.
    #[test]
    fn build_pull_only_cmd_solo_per_il_registry() {
        assert_eq!(build_pull_only_cmd("/tmp/d", &archive("img.tar.gz")), None);
        assert_eq!(
            build_pull_only_cmd("/tmp/d", &registry("")).as_deref(),
            Some(
                "cd /tmp/d && chmod +x install-container.sh && ./install-container.sh --pull-only"
            )
        );
        assert_eq!(
            build_pull_only_cmd("/tmp/d", &registry("reg:tag")).as_deref(),
            Some("cd /tmp/d && chmod +x install-container.sh && ./install-container.sh --pull-only reg:tag")
        );
    }

    #[test]
    fn resolve_image_spec_senza_sorgente_e_senza_archivio_va_al_registry() {
        assert_eq!(
            resolve_image_spec(None, "", ""),
            Ok(ImageSpec::Registry(String::new()))
        );
    }

    /// Compatibilità: un IDE più vecchio manda solo `image_tarball`. Non deve
    /// vedersi ignorare l'archivio scelto in favore del registry.
    #[test]
    fn resolve_image_spec_client_vecchio_resta_su_archivio() {
        assert_eq!(
            resolve_image_spec(None, "sws-runtime-2026.7.0-aarch64-image.tar.gz", ""),
            Ok(archive("sws-runtime-2026.7.0-aarch64-image.tar.gz"))
        );
    }

    #[test]
    fn resolve_image_spec_archive_senza_tarball_e_errore() {
        assert!(resolve_image_spec(Some("archive"), "", "").is_err());
    }

    #[test]
    fn resolve_image_spec_rifiuta_sorgente_sconosciuta() {
        assert!(resolve_image_spec(Some("ftp"), "", "").is_err());
    }

    #[test]
    fn resolve_image_spec_accetta_tag_e_digest() {
        assert!(resolve_image_spec(
            Some("registry"),
            "",
            "ghcr.io/soligolab/sws-runtime:latest-arm64"
        )
        .is_ok());
        assert!(resolve_image_spec(
            Some("registry"), "",
            "ghcr.io/soligolab/sws-runtime@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        ).is_ok());
    }

    /// Il riferimento finisce interpolato in un comando eseguito via SSH sul
    /// dispositivo: stessa classe di rischio di `remote_dir`.
    #[test]
    fn resolve_image_spec_rifiuta_riferimenti_pericolosi() {
        for cattivo in [
            "reg:tag; rm -rf /",
            "$(id)",
            "`id`",
            "reg tag",
            "reg:tag && reboot",
            // Verrebbe scambiato per una flag e scartato in silenzio.
            "--pull",
        ] {
            assert!(
                resolve_image_spec(Some("registry"), "", cattivo).is_err(),
                "accettato un riferimento pericoloso: {cattivo}"
            );
        }
    }

    #[test]
    fn restart_policy_is_safe_accetta_solo_i_tre_valori_systemd() {
        assert!(restart_policy_is_safe("always"));
        assert!(restart_policy_is_safe("on-failure"));
        assert!(restart_policy_is_safe("no"));
        assert!(!restart_policy_is_safe("unless-stopped")); // sintassi Docker, non systemd
        assert!(!restart_policy_is_safe("always; rm -rf /"));
        assert!(!restart_policy_is_safe(""));
    }

    #[test]
    fn build_manage_cmd_status_include_tutte_le_sezioni() {
        let cmd = build_manage_cmd("status", "", false, "").unwrap();
        assert!(cmd.contains("systemctl --user status $N"));
        // Non `is-enabled` (sempre "generated" per una unit quadlet, vedi nota
        // sopra build_manage_cmd) — il segnale vero è la riga WantedBy= letta
        // dal file sorgente.
        assert!(cmd.contains("grep -q '^WantedBy=' $Q/$N.container"));
        assert!(cmd.contains("loginctl show-user \"$USER\" --property=Linger"));
        // 2026-09-07 — lo status deve rispondere a «cosa c'è su questa
        // macchina», non solo «come sta la unit che mi aspetto»: prima
        // filtrava i container sul nome esatto, quindi non mostrava il
        // companion LVGL e su una macchina pulita stampava l'intestazione
        // nuda di podman, che si legge come un guasto invece che come
        // «non c'è niente».
        assert!(cmd.contains("systemctl --user status $V"));
        assert!(cmd.contains("podman ps -a --filter name=sws --filter name=clearhmi"));
        assert!(
            !cmd.contains("--filter name=sws-runtime")
                && !cmd.contains("--filter name=clearhmi-runtime"),
            "il filtro sul nome esatto nasconde il companion e gli estranei"
        );
        assert!(cmd.contains("nessun container del runtime su questa macchina"));
        assert!(cmd.contains("nessuna immagine del runtime"));
        // La trappola di `format!`: per far arrivare `{{.Names}}` a podman
        // servono quattro graffe nel sorgente. Se qualcuno le riduce, il
        // template esce come `{.Names}` e podman stampa una riga vuota.
        assert!(
            cmd.contains("{{.Names}}"),
            "il template Go deve arrivare a podman con le graffe doppie"
        );
    }

    #[test]
    fn build_manage_cmd_start_stop_restart() {
        for (action, expected) in [
            ("start", "systemctl --user start $N"),
            ("stop", "systemctl --user stop $N"),
            ("restart", "systemctl --user restart $N"),
        ] {
            assert_eq!(
                build_manage_cmd(action, "", false, "").unwrap(),
                format!("{FIND_UNITS}{expected}")
            );
        }
    }

    /// The device says which names it has: the new ones, the old ones of a
    /// panel installed before 2.29, and the new ones when nothing is installed.
    /// The lines run in a real shell, with a folder of units of their own.
    #[test]
    fn the_commands_find_the_units_under_both_names() {
        let home = tempfile::tempdir().unwrap();
        let units = home.path().join(".config/containers/systemd");
        std::fs::create_dir_all(&units).unwrap();
        let names = || {
            let out = std::process::Command::new("sh")
                .env("HOME", home.path())
                .args(["-c", &format!("{FIND_UNITS}echo $N $V")])
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        assert_eq!(names(), "clearhmi-runtime clearhmi-lvgl-viewer");
        std::fs::write(units.join("sws-runtime.container"), "").unwrap();
        assert_eq!(names(), "sws-runtime sws-lvgl-viewer");
        std::fs::write(units.join("clearhmi-runtime.container"), "").unwrap();
        assert_eq!(names(), "clearhmi-runtime clearhmi-lvgl-viewer");
    }

    #[test]
    fn l_archivio_si_toglie_solo_da_archivio() {
        assert_eq!(
            cmd_togli_archivio(
                "/tmp/sws-deploy",
                &ImageSpec::Archive("sws-runtime-2.12.0-rc.18-aarch64-image.tar.gz".into())
            )
            .as_deref(),
            Some("cd /tmp/sws-deploy && rm -f -- sws-runtime-2.12.0-rc.18-aarch64-image.tar.gz")
        );
        assert!(
            cmd_togli_archivio("/tmp/sws-deploy", &ImageSpec::Registry(String::new())).is_none()
        );
    }

    #[test]
    fn build_manage_cmd_prune_images() {
        assert_eq!(
            build_manage_cmd("prune_images", "", false, "").unwrap(),
            "podman image prune -a -f"
        );
    }

    /// `systemctl --user enable/disable` è un no-op per una unit generata da
    /// quadlet (verificato dal vivo: `is-enabled` non cambia dopo `disable`) —
    /// l'unica leva reale è la riga `WantedBy=` nel file .container stesso.
    #[test]
    fn build_manage_cmd_enable_disable_editano_wantedby_non_systemctl() {
        let en = build_manage_cmd("enable", "", false, "").unwrap();
        assert!(
            !en.contains("systemctl --user enable"),
            "deve editare il file, non chiamare enable: {en}"
        );
        assert!(en.contains("WantedBy"));
        assert!(en.contains("daemon-reload"));

        let dis = build_manage_cmd("disable", "", false, "").unwrap();
        assert!(
            !dis.contains("systemctl --user disable"),
            "deve editare il file, non chiamare disable: {dis}"
        );
        assert!(dis.contains("WantedBy"));
        assert!(dis.contains("daemon-reload"));
    }

    /// `enable`/`disable` NON devono portare `--now`: toccano solo
    /// l'abilitazione al boot, non lo stato corrente del servizio.
    #[test]
    fn build_manage_cmd_enable_disable_non_toccano_now() {
        assert!(!build_manage_cmd("enable", "", false, "")
            .unwrap()
            .contains("--now"));
        assert!(!build_manage_cmd("disable", "", false, "")
            .unwrap()
            .contains("--now"));
    }

    #[test]
    fn build_manage_cmd_set_restart_policy_riscrive_la_unit() {
        let cmd = build_manage_cmd("set_restart_policy", "on-failure", false, "").unwrap();
        assert_eq!(
            cmd,
            format!(
                "{FIND_UNITS}sed -i \"s/^Restart=.*/Restart=on-failure/\" \
                 $Q/$N.container && systemctl --user daemon-reload"
            )
        );
    }

    #[test]
    fn build_manage_cmd_set_restart_policy_rifiuta_valori_non_ammessi() {
        assert!(build_manage_cmd("set_restart_policy", "unless-stopped", false, "").is_err());
        assert!(build_manage_cmd("set_restart_policy", "always; rm -rf /", false, "").is_err());
    }

    /// `disable --now` + rimozione unit + `podman rm -f`, stesso ordine del
    /// blocco `--uninstall` in install-container.sh (righe 136-151) — senza
    /// purge non deve toccare i dati.
    #[test]
    fn build_manage_cmd_uninstall_senza_purge() {
        let cmd = build_manage_cmd("uninstall", "", false, "").unwrap();
        assert!(cmd.contains("systemctl --user disable --now $N"));
        assert!(cmd.contains("rm -f \"${Q:?}/${N:?}.container\" \"${Q:?}/${V:?}.container\""));
        assert!(cmd.contains("systemctl --user daemon-reload"));
        assert!(cmd.contains("podman rm -f $N $V"));
        assert!(
            !cmd.contains("rm -rf"),
            "senza purge non deve cancellare dati: {cmd}"
        );
    }

    /// Stesso principio di `build_purge_cmd_porta_lo_stesso_data`: il percorso
    /// dati deve essere quello scelto dall'utente, non un default indovinato.
    #[test]
    fn build_manage_cmd_uninstall_con_purge_usa_il_data_path_scelto() {
        let cmd = build_manage_cmd("uninstall", "", true, "/opt/hmi-data").unwrap();
        assert!(
            cmd.ends_with("rm -rf /opt/hmi-data"),
            "comando inatteso: {cmd}"
        );
    }

    #[test]
    fn build_manage_cmd_uninstall_con_purge_e_data_path_vuoto_usa_il_default() {
        let cmd = build_manage_cmd("uninstall", "", true, "").unwrap();
        assert!(
            cmd.ends_with(&format!(
                "rm -rf /data/user/hmi {}",
                hmi_core::prodotto::HOST_DATA_DIR_BEFORE
            )),
            "comando inatteso: {cmd}"
        );
    }

    /// Stessa classe di rischio di `validate_remote_path`: il path finisce
    /// interpolato in un comando eseguito via SSH o in locale.
    #[test]
    fn build_manage_cmd_uninstall_con_purge_rifiuta_data_path_pericoloso() {
        assert!(build_manage_cmd("uninstall", "", true, "/tmp/foo; rm -rf /").is_err());
        assert!(build_manage_cmd("uninstall", "", true, "relative/dir").is_err());
    }

    #[test]
    fn build_manage_cmd_rifiuta_azione_sconosciuta() {
        assert!(build_manage_cmd("reboot", "", false, "").is_err());
    }
}

#[cfg(test)]
mod tests_chiave_host {
    use super::{destinazione_ssh_sicura, e_chiave_host_cambiata, host_sicuro, utente_sicuro};

    /// Le righe vere, copiate da un tentativo fallito sul TC620 dopo un
    /// factory reset (2026-09-07).
    #[test]
    fn riconosce_le_righe_di_openssh() {
        assert!(e_chiave_host_cambiata(
            "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @"
        ));
        assert!(e_chiave_host_cambiata("Host key verification failed."));
        // Il resto del rumore di quel log NON deve accendere il pulsante.
        assert!(!e_chiave_host_cambiata(
            "user@tc620-a-p3-c6-0a1b2c.local: Permission denied (publickey,password)."
        ));
        assert!(!e_chiave_host_cambiata(
            "==> mkdir -p /tmp/sws-deploy sul device"
        ));
        assert!(!e_chiave_host_cambiata(""));
    }

    /// L'host arriva dalla UI e finisce in `ssh-keygen -R`: un trattino
    /// iniziale lo trasformerebbe in un'opzione.
    #[test]
    fn il_nome_host_e_controllato() {
        assert!(host_sicuro("tc620-a-p3-c6-0a1b2c.local"));
        assert!(host_sicuro("10.0.1.179"));
        assert!(!host_sicuro("-oProxyCommand=cosa"));
        assert!(!host_sicuro("host con spazi"));
        assert!(!host_sicuro("a/b"));
        assert!(!host_sicuro("host;rm -rf /"));
        assert!(!host_sicuro(""));
    }

    /// `{user}@{host}` è un argomento POSIZIONALE di ssh: un utente che comincia
    /// per `-` diventa un'opzione, e `-oProxyCommand=…` è un comando eseguito su
    /// questa macchina prima ancora di collegarsi.
    #[test]
    fn l_utente_ssh_e_controllato_come_l_host() {
        assert!(utente_sicuro("user"));
        assert!(utente_sicuro("pixsys"));
        assert!(utente_sicuro("svc.deploy_01"));
        assert!(!utente_sicuro("-oProxyCommand=touch${IFS}/tmp/pwn"));
        assert!(!utente_sicuro("user name"));
        assert!(!utente_sicuro("user@evil"));
        assert!(!utente_sicuro(""));
        assert!(!utente_sicuro(&"u".repeat(40)));
    }

    #[test]
    fn la_destinazione_rifiuta_se_uno_dei_due_e_cattivo() {
        assert!(destinazione_ssh_sicura("user", "wp630.local").is_ok());
        assert!(destinazione_ssh_sicura("-oProxyCommand=x", "wp630.local").is_err());
        assert!(destinazione_ssh_sicura("user", "-oProxyCommand=x").is_err());
        assert!(destinazione_ssh_sicura("", "wp630.local").is_err());
    }
}
