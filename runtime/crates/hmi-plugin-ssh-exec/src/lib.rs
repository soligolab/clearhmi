//! Source `ssh_exec`: a write of `true` to the command tag runs one command
//! over SSH on every enabled target, in parallel (plan
//! docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md, phase 2). The
//! power-cycle bench uses it to switch the devices off before the power goes.
//!
//! The source runs the `ssh` of the system (`openssh-client` is in the base
//! image). The password does not go on the command line: `ssh` asks it to a
//! small askpass script (`SSH_ASKPASS_REQUIRE=force`, OpenSSH 8.4 or later),
//! and the script reads it from the environment of that `ssh` only. The
//! environment of a process is readable by the same user only, the command
//! line by every user (same reason as `sshpass -e` in `packaging.rs`).

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use hmi_core::{
    SshExecConfig, SshExecTarget, TagDb, TagQuality, TagValue, TagWriteBus, WriteRequest,
};
use tokio::{process::Command, sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

/// The longest error text that goes into `last_error_tag`.
const MAX_ERROR_CHARS: usize = 200;

/// The result of the command on one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub ok: bool,
    /// Empty after a success.
    pub error: String,
}

impl Outcome {
    fn failed(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: error.into(),
        }
    }
}

/// `true` when the value says «yes». A tag without a good value says «no».
fn truthy_value(v: &TagValue) -> bool {
    match v {
        TagValue::Bool(b) => *b,
        TagValue::Int(i) => *i != 0,
        TagValue::Float(f) => *f != 0.0,
        TagValue::Str(t) => matches!(t.trim(), "1" | "true" | "on"),
        _ => false,
    }
}

fn truthy(v: Option<hmi_core::TagState>) -> bool {
    v.filter(|s| s.quality == TagQuality::Good)
        .is_some_and(|s| truthy_value(&s.value))
}

/// An address that `ssh` takes as an address and never as an option: no
/// leading `-`, no spaces, only the characters of a name, IPv4 or IPv6.
pub fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && !h.starts_with('-')
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_:[]%".contains(c))
}

/// The address to use now: the text of `host_tag` if it has one, else `host`.
pub async fn host_of(t: &SshExecTarget, db: &TagDb) -> Option<String> {
    if let Some(tag) = &t.host_tag {
        if let Some(TagValue::Str(h)) = db.get(tag).await.map(|s| s.value) {
            let h = h.trim();
            if !h.is_empty() {
                return Some(h.to_string());
            }
        }
    }
    t.host
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(str::to_string)
}

/// Whether the target takes part in the command.
pub async fn enabled(t: &SshExecTarget, db: &TagDb) -> bool {
    match &t.enabled_tag {
        Some(tag) => truthy(db.get(tag).await),
        None => true,
    }
}

/// The arguments of `ssh` for one target. The address comes after `--`, so
/// it is never read as an option.
pub fn ssh_args(cfg: &SshExecConfig, host: &str) -> Vec<String> {
    let connect_s = (cfg.timeout_ms / 1000).clamp(1, 10);
    let mut a: Vec<String> = vec!["-n".into(), "-T".into()];
    let mut opt = |o: String| {
        a.push("-o".into());
        a.push(o);
    };
    opt(format!("ConnectTimeout={connect_s}"));
    if cfg.password.is_some() {
        opt("PreferredAuthentications=password,keyboard-interactive".into());
        opt("NumberOfPasswordPrompts=1".into());
    } else {
        // Keys only: without a password nobody can answer a prompt.
        opt("BatchMode=yes".into());
    }
    if cfg.accept_any_host_key {
        opt("StrictHostKeyChecking=no".into());
        opt("UserKnownHostsFile=/dev/null".into());
        opt("LogLevel=ERROR".into());
    } else {
        opt("StrictHostKeyChecking=accept-new".into());
    }
    a.extend([
        "-p".into(),
        cfg.port.to_string(),
        "-l".into(),
        cfg.username.clone(),
        "--".into(),
        host.to_string(),
        cfg.command.clone(),
    ]);
    a
}

/// Writes the askpass script of a source: it prints the password of the
/// environment variable `HMI_SSH_PASSWORD`. The script holds no secret.
pub fn write_askpass(dir: &Path, source: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let source: String = source
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let path = dir.join(format!("sws-ssh-askpass-{}-{source}", std::process::id()));
    std::fs::write(&path, "#!/bin/sh\nprintf '%s\\n' \"$HMI_SSH_PASSWORD\"\n")?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
    Ok(path)
}

/// The last line of `stderr` that says something, cut to a short text.
fn last_line(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let line = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("");
    line.chars().take(MAX_ERROR_CHARS).collect()
}

/// Runs the command on one host and waits for it, at most `timeout_ms`.
pub async fn run_one(
    program: &str,
    cfg: &SshExecConfig,
    host: &str,
    askpass: Option<&Path>,
) -> Outcome {
    if !valid_host(host) {
        return Outcome::failed(format!("not a valid address: «{host}»"));
    }
    let mut cmd = Command::new(program);
    cmd.args(ssh_args(cfg, host))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(pw) = &cfg.password {
        let Some(askpass) = askpass else {
            return Outcome::failed("no askpass script for the password");
        };
        cmd.env("SSH_ASKPASS", askpass)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("HMI_SSH_PASSWORD", pw);
    }
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Outcome::failed(format!("{program} does not start: {e}")),
    };
    let timeout = Duration::from_millis(cfg.timeout_ms.max(1000));
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Err(_) => Outcome::failed(format!("no end after {} ms", timeout.as_millis())),
        Ok(Err(e)) => Outcome::failed(format!("{program}: {e}")),
        Ok(Ok(out)) if out.status.success() => Outcome {
            ok: true,
            error: String::new(),
        },
        Ok(Ok(out)) => {
            let code = out
                .status
                .code()
                .map_or_else(|| "signal".to_string(), |c| c.to_string());
            let why = last_line(&out.stderr);
            Outcome::failed(if why.is_empty() {
                format!("exit {code}")
            } else {
                format!("exit {code}: {why}")
            })
        }
    }
}

async fn write(db: &TagDb, tag: &Option<String>, value: TagValue) {
    if let Some(tag) = tag {
        db.ingest(tag.clone(), value, TagQuality::Good).await;
    }
}

/// Runs the command on every enabled target, in parallel, and writes the
/// result of each. A disabled target keeps its last result.
pub async fn run_command(
    program: &str,
    cfg: &Arc<SshExecConfig>,
    db: &Arc<TagDb>,
    askpass: Option<&Path>,
) -> (usize, usize) {
    let mut set = JoinSet::new();
    for (i, t) in cfg.targets.iter().enumerate() {
        if !enabled(t, db).await {
            continue;
        }
        let host = host_of(t, db).await;
        let (cfg, db, program) = (cfg.clone(), db.clone(), program.to_string());
        let askpass = askpass.map(Path::to_path_buf);
        set.spawn(async move {
            let out = match host {
                Some(h) => run_one(&program, &cfg, &h, askpass.as_deref()).await,
                None => Outcome::failed("no address"),
            };
            let t = &cfg.targets[i];
            write(&db, &t.ok_tag, TagValue::Bool(out.ok)).await;
            write(&db, &t.last_error_tag, TagValue::Str(out.error.clone())).await;
            if !out.ok {
                warn!(source = %cfg.id, target = i, error = %out.error, "ssh: the command failed");
            }
            out.ok
        });
    }
    let (mut ok, mut failed) = (0, 0);
    while let Some(r) = set.join_next().await {
        match r {
            Ok(true) => ok += 1,
            _ => failed += 1,
        }
    }
    (ok, failed)
}

/// The source loop, with the `ssh` of the system.
pub async fn run(
    cfg: SshExecConfig,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    cancel: CancellationToken,
) {
    run_with_program("ssh", cfg, db, bus, cancel).await;
}

/// The source loop. `program` is `ssh`; the tests give a fake one.
pub async fn run_with_program(
    program: &str,
    cfg: SshExecConfig,
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    cancel: CancellationToken,
) {
    if cfg.command.trim().is_empty() || cfg.command_tag.trim().is_empty() {
        info!(source = %cfg.id, "ssh: no command or no command tag, the source does nothing");
        cancel.cancelled().await;
        return;
    }
    let askpass = match cfg.password {
        Some(_) => match write_askpass(&std::env::temp_dir(), &cfg.id) {
            Ok(p) => Some(p),
            Err(e) => {
                warn!(source = %cfg.id, "ssh: cannot write the askpass script: {e}");
                None
            }
        },
        None => None,
    };
    let (tx, mut rx) = mpsc::channel::<WriteRequest>(8);
    bus.register(cfg.command_tag.clone(), tx).await;
    db.ingest(
        cfg.command_tag.clone(),
        TagValue::Bool(false),
        TagQuality::Good,
    )
    .await;
    info!(source = %cfg.id, targets = cfg.targets.len(), "SSH command source started");
    let cfg = Arc::new(cfg);
    loop {
        let req = tokio::select! {
            _ = cancel.cancelled() => break,
            r = rx.recv() => match r {
                Some(r) => r,
                None => break,
            },
        };
        if !truthy_value(&req.2) {
            continue;
        }
        db.ingest(
            cfg.command_tag.clone(),
            TagValue::Bool(true),
            TagQuality::Good,
        )
        .await;
        let (ok, failed) = tokio::select! {
            _ = cancel.cancelled() => break,
            r = run_command(program, &cfg, &db, askpass.as_deref()) => r,
        };
        info!(source = %cfg.id, ok, failed, "ssh: command done");
        // A press during the run does not run the command a second time.
        while rx.try_recv().is_ok() {}
        db.ingest(
            cfg.command_tag.clone(),
            TagValue::Bool(false),
            TagQuality::Good,
        )
        .await;
    }
    if let Some(p) = askpass {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests;
