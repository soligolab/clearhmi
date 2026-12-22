//! The OPC UA client certificate of the runtime (plan
//! `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P10).
//!
//! Before 18-12-2026 the client used `create_sample_keypair(true)` only.
//! async-opcua then writes its sample subject (`C=IE, ST=Dublin`, O and OU
//! equal to the application name) with a validity of 365 days, and nobody
//! renews the certificate. After one year a strict server refuses SWS.
//!
//! Decision of the maintainer (17-12-2026):
//! - a NEW certificate has the subject CN «SWS Runtime», O «SWS», OU = the
//!   source id, C «IT», no ST, and a validity of 5 years;
//! - a certificate that exists stays until it expires;
//! - a certificate that is expired, or that expires within 30 days, is made
//!   again. The caller logs an INFO line with the new thumbprint;
//! - the temporary clients (history, browse, Euromap) use the same subject.
//!
//! SWS writes the key pair into the PKI dir before `ClientBuilder::client()`.
//! async-opcua then finds `own/cert.der` and `private/private.pem` and uses
//! them. `create_sample_keypair(true)` stays on as a fallback: if this module
//! cannot write the files, the client still gets a certificate.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use opcua::crypto::{CertificateStore, KeySize, PrivateKey, X509Data, X509};

/// The application URI of the runtime. It is the first subject alternative
/// name of the certificate, and the client sends the same value in its
/// `ApplicationDescription`: a server compares the two.
pub const APPLICATION_URI: &str = "urn:sws-runtime";
/// CN of the client certificate, for every client (long-lived and temporary).
pub const COMMON_NAME: &str = "SWS Runtime";
/// O of the client certificate.
pub const ORGANIZATION: &str = "SWS";
/// C of the client certificate.
pub const COUNTRY: &str = "IT";
/// Validity of a new certificate: five years, with one leap day.
pub const VALIDITY_DAYS: u32 = 5 * 365 + 1;
/// A certificate that expires within this number of days is made again.
pub const RENEW_BEFORE_DAYS: i64 = 30;

const RSA_KEY_BITS: u32 = 2048;
const SECONDS_PER_DAY: i64 = 86_400;

/// Paths of the own certificate and private key, as async-opcua reads them
/// (`async-opcua-crypto`, `certificate_store.rs`: `OWN_CERTIFICATE_PATH`,
/// `OWN_PRIVATE_KEY_PATH`). `CertificateStore` gives them back from the PKI
/// dir, so the layout is not written twice.
fn own_paths(pki_dir: &Path) -> (PathBuf, PathBuf) {
    let store = CertificateStore::new(pki_dir);
    (store.own_certificate_path(), store.own_private_key_path())
}

/// The subject and the names of a new client certificate.
///
/// `organizational_unit` is the source id. A temporary client uses the id of
/// the source it reads for. The subject alternative names are the
/// application URI, then `localhost`, the loopback addresses, the host name
/// and its addresses: the same list as the async-opcua default.
pub fn x509_data(organizational_unit: &str) -> X509Data {
    X509Data {
        key_size: RSA_KEY_BITS,
        common_name: COMMON_NAME.to_string(),
        organization: ORGANIZATION.to_string(),
        organizational_unit: escape_name_value(organizational_unit),
        country: COUNTRY.to_string(),
        // Empty: async-opcua leaves out an empty field of the subject.
        state: String::new(),
        alt_host_names: X509Data::alt_host_names(APPLICATION_URI, None, true, true, true),
        certificate_duration_days: VALIDITY_DAYS,
    }
}

/// async-opcua joins the subject as an RFC 4514 string («CN=…,OU=…») and
/// parses it again. A source id with a comma or a plus would break the
/// subject. Each special character becomes a hex escape (`\2C`): the parser
/// of `x509-cert` splits on a raw separator only.
fn escape_name_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            ',' | '+' | '"' | '\\' | '<' | '>' | ';' | '=' | '#' | ' ' => {
                out.push_str(&format!("\\{:02X}", c as u32))
            }
            c if c.is_control() => {
                let mut buf = [0u8; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("\\{b:02X}"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// Why a certificate is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// There is no certificate in the PKI dir: first start of the source.
    Missing,
    /// The certificate or the key cannot be read, or the two do not match.
    Unusable(String),
    /// The certificate expired. The value is its `not_after`, in UNIX seconds.
    Expired(i64),
    /// The certificate expires within [`RENEW_BEFORE_DAYS`]. The value is its
    /// `not_after`, in UNIX seconds.
    ExpiresSoon(i64),
}

/// What [`ensure`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The certificate is good and stays. The value is its `not_after`.
    Kept(i64),
    /// A new certificate is on disk.
    Created {
        reason: Reason,
        /// SHA-1 thumbprint in hexadecimal, as OPC UA servers show it.
        thumbprint: String,
        /// `not_after` of the new certificate, in UNIX seconds.
        not_after: i64,
    },
    /// The files cannot be written. async-opcua falls back to its sample
    /// certificate.
    Failed(String),
}

/// The current time in UNIX seconds.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Decide if the certificate of `pki_dir` must be made again, at the time
/// `now` (UNIX seconds). `Ok(not_after)` means: keep it.
pub fn needs_new(pki_dir: &Path, now: i64) -> Result<i64, Reason> {
    let (cert_path, key_path) = own_paths(pki_dir);
    if !cert_path.exists() {
        return Err(Reason::Missing);
    }
    let cert = CertificateStore::read_cert(&cert_path).map_err(Reason::Unusable)?;
    let key = CertificateStore::read_pkey(&key_path).map_err(Reason::Unusable)?;
    if !pair_matches(&cert, &key) {
        return Err(Reason::Unusable(
            "the private key does not match the certificate".to_string(),
        ));
    }
    let not_after = cert
        .not_after()
        .map_err(|e| Reason::Unusable(format!("no expiry date: {e}")))?
        .timestamp();
    if not_after <= now {
        Err(Reason::Expired(not_after))
    } else if not_after - now <= RENEW_BEFORE_DAYS * SECONDS_PER_DAY {
        Err(Reason::ExpiresSoon(not_after))
    } else {
        Ok(not_after)
    }
}

/// The private key signs, the public key of the certificate verifies. This
/// finds a pair that a stop between the two writes of [`ensure`] left
/// mixed.
fn pair_matches(cert: &X509, key: &PrivateKey) -> bool {
    let Ok(public) = cert.public_key() else {
        return false;
    };
    let data = b"sws-runtime client certificate check";
    let mut signature = vec![0u8; key.size()];
    match key.sign_sha256(data, &mut signature) {
        Ok(n) => public.verify_sha256(data, &signature[..n]).unwrap_or(false),
        Err(_) => false,
    }
}

/// Make sure that `pki_dir` has a usable client certificate, at the time
/// `now` (UNIX seconds). A good certificate stays as it is, whatever its
/// subject. A missing, unusable, expired or expiring certificate is made
/// again with [`x509_data`]`(organizational_unit)`.
///
/// This is blocking: an RSA key costs from 0.1 s to some seconds. Call it
/// from `spawn_blocking` in async code.
pub fn ensure(pki_dir: &Path, organizational_unit: &str, now: i64) -> Outcome {
    // One check at a time on the same dir. A stop of the source does not stop
    // `spawn_blocking`: a save during the first RSA key (some seconds on a
    // panel) starts a second check next to the first. Without the lock both
    // find no certificate, both write the same temporary files, and the pair
    // on disk can mix two keys, or the log can show the wrong thumbprint.
    let lock = dir_lock(pki_dir);
    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let reason = match needs_new(pki_dir, now) {
        Ok(not_after) => return Outcome::Kept(not_after),
        Err(r) => r,
    };
    match write_new(pki_dir, organizational_unit) {
        Ok(cert) => Outcome::Created {
            reason,
            thumbprint: cert.thumbprint().as_hex_string(),
            not_after: cert.not_after().map(|t| t.timestamp()).unwrap_or_default(),
        },
        Err(e) => Outcome::Failed(e),
    }
}

/// The lock of one PKI dir. The map keeps weak references, so the
/// one-shot dirs of the temporary clients do not stay in it.
fn dir_lock(pki_dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>> = OnceLock::new();
    let mut locks = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    locks.retain(|_, w| w.strong_count() > 0);
    if let Some(lock) = locks.get(pki_dir).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(pki_dir.to_path_buf(), Arc::downgrade(&lock));
    lock
}

/// Write a new key pair. Each file goes first to a temporary name, then it
/// is renamed: a reader never sees half a file. The key goes in first. A
/// stop between the two renames leaves a pair that does not match, and
/// [`needs_new`] finds it at the next start.
fn write_new(pki_dir: &Path, organizational_unit: &str) -> Result<X509, String> {
    let (cert_path, key_path) = own_paths(pki_dir);
    let cert_tmp = with_suffix(&cert_path, ".new.der");
    let key_tmp = with_suffix(&key_path, ".new.pem");
    let (cert, _key) = CertificateStore::create_certificate_and_key(
        &x509_data(organizational_unit),
        true,
        &cert_tmp,
        &key_tmp,
    )?;
    restrict_key_file(&key_tmp);
    std::fs::rename(&key_tmp, &key_path)
        .map_err(|e| format!("cannot move {}: {e}", key_tmp.display()))?;
    std::fs::rename(&cert_tmp, &cert_path)
        .map_err(|e| format!("cannot move {}: {e}", cert_tmp.display()))?;
    Ok(cert)
}

/// `own/cert.der` → `own/cert.der.new.der`. The extension stays `.der` /
/// `.pem`, because `CertificateStore::read_cert` reads by extension.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Only the owner reads the private key. async-opcua writes it with the
/// default mode of the process.
#[cfg(unix)]
fn restrict_key_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_key_file(_path: &Path) {}

/// `not_after` as a date, `YYYY-MM-DD`, for the log line.
pub fn date_of(unix_s: i64) -> String {
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm):
    // no extra crate for one log line.
    let days = unix_s.div_euclid(SECONDS_PER_DAY);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = SECONDS_PER_DAY;

    fn subject(pki: &Path) -> String {
        let (cert_path, _) = own_paths(pki);
        CertificateStore::read_cert(&cert_path)
            .unwrap()
            .subject_name()
    }

    /// One RSA key costs approximately nine seconds in a debug build. This
    /// test makes ONE key, and moves `now` to try every threshold on it.
    #[test]
    fn a_new_certificate_has_the_sws_subject_and_lives_five_years() {
        let dir = tempfile::tempdir().unwrap();
        let now = unix_now();

        let Outcome::Created {
            reason,
            thumbprint,
            not_after,
        } = ensure(dir.path(), "plc1", now)
        else {
            panic!("no certificate made");
        };
        assert_eq!(reason, Reason::Missing);
        assert_eq!(thumbprint.len(), 40, "SHA-1 in hexadecimal");

        let s = subject(dir.path());
        assert!(s.contains("CN=SWS Runtime"), "{s}");
        assert!(s.contains("O=SWS"), "{s}");
        assert!(s.contains("OU=plc1"), "{s}");
        assert!(s.contains("C=IT"), "{s}");
        assert!(!s.contains("Dublin"), "{s}");
        assert!(!s.contains("ST="), "{s}");
        assert!(!s.contains("C=IE"), "{s}");

        let (cert_path, _) = own_paths(dir.path());
        let cert = CertificateStore::read_cert(&cert_path).unwrap();
        let life = cert.not_after().unwrap().timestamp() - cert.not_before().unwrap().timestamp();
        assert_eq!(life, i64::from(VALIDITY_DAYS) * DAY);
        assert!(life >= 5 * 365 * DAY);
        assert!(
            cert.is_application_uri_valid(APPLICATION_URI).is_ok(),
            "the first alternative name is the application URI"
        );
        // No temporary file stays behind.
        let own: Vec<_> = std::fs::read_dir(cert_path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(own, vec![std::ffi::OsString::from("cert.der")]);

        // A second start keeps the same certificate.
        let bytes = std::fs::read(&cert_path).unwrap();
        assert_eq!(ensure(dir.path(), "plc1", now), Outcome::Kept(not_after));
        assert_eq!(std::fs::read(&cert_path).unwrap(), bytes);

        // A temporary client (other application name) on the same dir: the
        // library reads the pair and does not make its sample one. So the
        // CN stays «SWS Runtime», not «SWS Runtime (browse)».
        let client = crate::build_client_builder(dir.path(), true)
            .application_name("SWS Runtime (browse)")
            .client();
        assert!(client.is_ok());
        drop(client);
        assert_eq!(std::fs::read(&cert_path).unwrap(), bytes);
        assert!(subject(dir.path()).contains("CN=SWS Runtime,"));

        // The thresholds, on the same certificate.
        assert_eq!(needs_new(dir.path(), not_after - 60 * DAY), Ok(not_after));
        assert_eq!(needs_new(dir.path(), not_after - 31 * DAY), Ok(not_after));
        assert_eq!(
            needs_new(dir.path(), not_after - 10 * DAY),
            Err(Reason::ExpiresSoon(not_after))
        );
        assert_eq!(
            needs_new(dir.path(), not_after - 30 * DAY),
            Err(Reason::ExpiresSoon(not_after))
        );
        assert_eq!(
            needs_new(dir.path(), not_after + DAY),
            Err(Reason::Expired(not_after))
        );
    }

    /// An expired certificate of the old kind (async-opcua sample subject) is
    /// made again with the new subject. A key that does not match is found.
    #[test]
    fn an_expired_certificate_is_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let (cert_path, key_path) = own_paths(dir.path());

        // The certificate of today: async-opcua sample subject, 365 days.
        let mut old = x509_data("ignored");
        old.common_name = "SWS Runtime".into();
        old.organization = "SWS Runtime".into();
        old.organizational_unit = "SWS Runtime".into();
        old.country = "IE".into();
        old.state = "Dublin".into();
        old.certificate_duration_days = 365;
        CertificateStore::create_certificate_and_key(&old, false, &cert_path, &key_path).unwrap();
        let old_bytes = std::fs::read(&cert_path).unwrap();
        assert!(subject(dir.path()).contains("Dublin"));

        // Today it stays: an existing certificate keeps its subject.
        assert!(matches!(
            ensure(dir.path(), "plc1", unix_now()),
            Outcome::Kept(_)
        ));
        assert_eq!(std::fs::read(&cert_path).unwrap(), old_bytes);

        // In 400 days it is expired.
        let later = unix_now() + 400 * DAY;
        let Outcome::Created {
            reason, thumbprint, ..
        } = ensure(dir.path(), "plc,1", later)
        else {
            panic!("the expired certificate stays");
        };
        assert!(matches!(reason, Reason::Expired(_)), "{reason:?}");
        // A comma in the source id stays in the OU and does not split it.
        let s = subject(dir.path());
        assert!(s.contains("C=IT") && !s.contains("Dublin"), "{s}");
        assert!(s.contains(r"OU=plc\,1"), "{s}");
        let new_cert = CertificateStore::read_cert(&cert_path).unwrap();
        assert_eq!(new_cert.thumbprint().as_hex_string(), thumbprint);
        assert_ne!(std::fs::read(&cert_path).unwrap(), old_bytes);
        let new_key = CertificateStore::read_pkey(&key_path).unwrap();
        assert!(pair_matches(&new_cert, &new_key));

        // The old key next to the new certificate: a stop between the two
        // renames. The pair check finds it.
        let old_cert = X509::from_der(&old_bytes).unwrap();
        assert!(!pair_matches(&old_cert, &new_key));
        std::fs::write(&cert_path, &old_bytes).unwrap();
        assert!(matches!(
            needs_new(dir.path(), unix_now()),
            Err(Reason::Unusable(_))
        ));
    }

    /// The temporary clients have the same subject: CN «SWS Runtime», not
    /// «SWS Runtime (browse)».
    #[test]
    fn a_temporary_client_has_the_same_subject() {
        let d = x509_data("plc1");
        assert_eq!(d.common_name, COMMON_NAME);
        assert_eq!(d.organization, ORGANIZATION);
        assert_eq!(d.organizational_unit, "plc1");
        assert_eq!(d.country, COUNTRY);
        assert!(d.state.is_empty());
        assert_eq!(d.certificate_duration_days, VALIDITY_DAYS);
        assert_eq!(
            d.alt_host_names.iter().next().as_deref(),
            Some(APPLICATION_URI)
        );
    }

    /// Two checks on the same dir at the same time (a save during the first
    /// RSA key): only one makes a certificate, the other finds it. The pair on
    /// disk matches, and its thumbprint is the one of the log line.
    #[test]
    fn two_checks_at_the_same_time_make_one_certificate() {
        let dir = tempfile::tempdir().unwrap();
        let start = Arc::new(std::sync::Barrier::new(2));
        let outcomes: Vec<Outcome> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    let start = start.clone();
                    let dir = dir.path();
                    s.spawn(move || {
                        start.wait();
                        ensure(dir, "plc1", unix_now())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let created: Vec<&String> = outcomes
            .iter()
            .filter_map(|o| match o {
                Outcome::Created { thumbprint, .. } => Some(thumbprint),
                _ => None,
            })
            .collect();
        assert_eq!(created.len(), 1, "{outcomes:?}");
        assert!(
            outcomes.iter().any(|o| matches!(o, Outcome::Kept(_))),
            "{outcomes:?}"
        );
        let (cert_path, key_path) = own_paths(dir.path());
        let cert = CertificateStore::read_cert(&cert_path).unwrap();
        let key = CertificateStore::read_pkey(&key_path).unwrap();
        assert!(pair_matches(&cert, &key));
        assert_eq!(&cert.thumbprint().as_hex_string(), created[0]);
    }

    #[test]
    fn the_lock_of_a_dir_is_shared_and_then_dropped() {
        let a = dir_lock(Path::new("/x/pki-a"));
        let a2 = dir_lock(Path::new("/x/pki-a"));
        assert!(Arc::ptr_eq(&a, &a2));
        let b = dir_lock(Path::new("/x/pki-b"));
        assert!(!Arc::ptr_eq(&a, &b));
        let weak = Arc::downgrade(&a);
        drop((a, a2, b));
        // Nobody holds it: the map keeps no strong reference.
        assert_eq!(weak.strong_count(), 0);
    }

    #[test]
    fn a_source_id_with_separators_is_escaped() {
        assert_eq!(escape_name_value("plc-1_a"), "plc-1_a");
        assert_eq!(escape_name_value("a,b+c"), r"a\2Cb\2Bc");
        assert_eq!(escape_name_value("x=y #1"), r"x\3Dy\20\231");
        assert_eq!(escape_name_value("città"), "città");
    }

    #[test]
    fn a_missing_certificate_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(needs_new(dir.path(), unix_now()), Err(Reason::Missing));
    }

    #[test]
    fn the_date_of_the_log_line() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(951_782_400), "2000-02-29");
        assert_eq!(date_of(1_798_675_200), "2026-12-31");
    }
}
