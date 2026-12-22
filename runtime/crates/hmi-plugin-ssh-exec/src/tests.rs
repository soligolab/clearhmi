//! Tests with a fake `ssh`: a shell script that answers by the address, and
//! that reads the password through `SSH_ASKPASS` as the real one does.

use super::*;

const PASSWORD: &str = "s3cret";

/// Writes the fake `ssh` in a new folder and gives its path.
fn fake_ssh(name: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("sws-ssh-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ssh");
    let script = format!(
        r#"#!/bin/sh
while [ "$1" != "--" ]; do shift; done
host="$2"
case "$host" in
  good) pw=$("$SSH_ASKPASS"); [ "$pw" = "{PASSWORD}" ] || {{ echo "wrong password: $pw" >&2; exit 5; }}; exit 0 ;;
  bad) echo "warning: something" >&2; echo "Permission denied (password)." >&2; exit 255 ;;
  slow) sleep 5; exit 0 ;;
  *) exit 1 ;;
esac
"#
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into_owned()
}

fn config(targets: Vec<SshExecTarget>) -> SshExecConfig {
    SshExecConfig {
        id: "ssh".into(),
        enabled: true,
        username: "root".into(),
        password: Some(PASSWORD.into()),
        command: "reboot".into(),
        port: 22,
        timeout_ms: 3000,
        command_tag: "ssh.run".into(),
        accept_any_host_key: false,
        targets,
    }
}

fn target(n: usize) -> SshExecTarget {
    SshExecTarget {
        ok_tag: Some(format!("d{n}.ok")),
        last_error_tag: Some(format!("d{n}.error")),
        ..Default::default()
    }
}

async fn value(db: &TagDb, id: &str) -> Option<TagValue> {
    db.get(id).await.map(|s| s.value)
}

#[test]
fn an_address_is_never_an_option() {
    assert!(valid_host("10.0.1.20"));
    assert!(valid_host("tc620-a.local"));
    assert!(valid_host("fe80::1%eth0"));
    assert!(!valid_host("-oProxyCommand=touch /tmp/x"));
    assert!(!valid_host("a b"));
    assert!(!valid_host("a;reboot"));
    assert!(!valid_host(""));
}

#[test]
fn the_arguments_keep_the_password_out_and_the_address_after_the_options() {
    let cfg = config(vec![]);
    let a = ssh_args(&cfg, "10.0.0.5");
    assert!(!a.iter().any(|x| x.contains(PASSWORD)));
    let dash = a.iter().position(|x| x == "--").unwrap();
    assert_eq!(&a[dash + 1..], ["10.0.0.5", "reboot"]);
    assert!(a.contains(&"StrictHostKeyChecking=accept-new".to_string()));
    assert!(!a.contains(&"BatchMode=yes".to_string()));

    let keys = SshExecConfig {
        password: None,
        accept_any_host_key: true,
        ..config(vec![])
    };
    let a = ssh_args(&keys, "h");
    assert!(a.contains(&"BatchMode=yes".to_string()));
    assert!(a.contains(&"StrictHostKeyChecking=no".to_string()));
    assert!(a.contains(&"UserKnownHostsFile=/dev/null".to_string()));
}

#[tokio::test]
async fn one_target_success_failure_and_timeout() {
    let ssh = fake_ssh("one");
    let dir = std::env::temp_dir();
    let askpass = write_askpass(&dir, "one").unwrap();
    let cfg = config(vec![]);
    assert_eq!(
        run_one(&ssh, &cfg, "good", Some(&askpass)).await,
        Outcome {
            ok: true,
            error: String::new()
        }
    );
    let bad = run_one(&ssh, &cfg, "bad", Some(&askpass)).await;
    assert_eq!(bad.error, "exit 255: Permission denied (password).");
    let wrong = SshExecConfig {
        password: Some("nope".into()),
        ..config(vec![])
    };
    let w = run_one(&ssh, &wrong, "good", Some(&askpass)).await;
    assert_eq!(w.error, "exit 5: wrong password: nope");
    let short = SshExecConfig {
        timeout_ms: 1000,
        ..config(vec![])
    };
    let t0 = std::time::Instant::now();
    let slow = run_one(&ssh, &short, "slow", Some(&askpass)).await;
    assert_eq!(slow.error, "no end after 1000 ms");
    assert!(t0.elapsed() < Duration::from_secs(3));
    let missing = run_one("/no/such/ssh", &cfg, "good", Some(&askpass)).await;
    assert!(
        missing.error.starts_with("/no/such/ssh does not start"),
        "{}",
        missing.error
    );
    let _ = std::fs::remove_file(askpass);
}

#[tokio::test]
async fn a_write_of_true_runs_the_command_on_the_enabled_targets() {
    let ssh = fake_ssh("source");
    let db = Arc::new(TagDb::new(64));
    let bus = Arc::new(TagWriteBus::new());
    db.ingest(
        "d1.host".into(),
        TagValue::Str("bad".into()),
        TagQuality::Good,
    )
    .await;
    db.ingest("d2.on".into(), TagValue::Bool(false), TagQuality::Good)
        .await;
    db.ingest(
        "d4.host".into(),
        TagValue::Str("-oProxyCommand=x".into()),
        TagQuality::Good,
    )
    .await;
    let cfg = config(vec![
        SshExecTarget {
            host: Some("good".into()),
            ..target(0)
        },
        SshExecTarget {
            host_tag: Some("d1.host".into()),
            host: Some("good".into()),
            ..target(1)
        },
        SshExecTarget {
            host: Some("good".into()),
            enabled_tag: Some("d2.on".into()),
            ..target(2)
        },
        target(3),
        SshExecTarget {
            host_tag: Some("d4.host".into()),
            ..target(4)
        },
    ]);
    let cancel = CancellationToken::new();
    let task = tokio::spawn(run_with_program(
        Box::leak(ssh.into_boxed_str()),
        cfg,
        db.clone(),
        bus.clone(),
        cancel.clone(),
    ));
    // The source starts with the command tag at false.
    for _ in 0..50 {
        if value(&db, "ssh.run").await.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(value(&db, "ssh.run").await, Some(TagValue::Bool(false)));
    // A write of false does nothing.
    bus.write("ssh.run", TagValue::Bool(false)).await.unwrap();
    bus.write("ssh.run", TagValue::Bool(true)).await.unwrap();
    for _ in 0..200 {
        if value(&db, "d0.ok").await.is_some()
            && value(&db, "ssh.run").await == Some(TagValue::Bool(false))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(value(&db, "d0.ok").await, Some(TagValue::Bool(true)));
    assert_eq!(
        value(&db, "d0.error").await,
        Some(TagValue::Str(String::new()))
    );
    // host_tag wins over host.
    assert_eq!(value(&db, "d1.ok").await, Some(TagValue::Bool(false)));
    assert_eq!(
        value(&db, "d1.error").await,
        Some(TagValue::Str(
            "exit 255: Permission denied (password).".into()
        ))
    );
    // A disabled target is not touched.
    assert_eq!(value(&db, "d2.ok").await, None);
    assert_eq!(
        value(&db, "d3.error").await,
        Some(TagValue::Str("no address".into()))
    );
    assert_eq!(
        value(&db, "d4.error").await,
        Some(TagValue::Str(
            "not a valid address: «-oProxyCommand=x»".into()
        ))
    );
    assert_eq!(value(&db, "ssh.run").await, Some(TagValue::Bool(false)));
    cancel.cancel();
    task.await.unwrap();
}

#[tokio::test]
async fn without_a_command_the_source_takes_no_tag() {
    let db = Arc::new(TagDb::new(16));
    let bus = Arc::new(TagWriteBus::new());
    let cfg = SshExecConfig {
        command: String::new(),
        ..config(vec![target(0)])
    };
    let cancel = CancellationToken::new();
    let task = tokio::spawn(run(cfg, db.clone(), bus.clone(), cancel.clone()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(bus.write("ssh.run", TagValue::Bool(true)).await.is_err());
    cancel.cancel();
    task.await.unwrap();
}
