//! The environment variables of the product: `HMI_*`, and the `SWS_*` names
//! they had until 2.28 (plan docs/plans/2026-12-20-rinomina-clearhmi.md, step
//! B3, decisions 2 and 6).
//!
//! The code reads only `HMI_*`. At start, before any thread, a program calls
//! [`adopt_old_names`]: every `SWS_X` without an `HMI_X` is copied into
//! `HMI_X`. So a panel whose units and `runtime.env` still say `SWS_*` works as
//! before, and when the two names are both there `HMI_*` wins. The files that
//! this product writes on a device keep the `SWS_*` names until 2.31: a return
//! to a 2.28 image must still find its variables there.
//!
//! Step B5 (2.31) removes this module.

/// The prefix of the variables of the product.
pub const PREFIX: &str = "HMI_";
/// The prefix until 2.28.
pub const OLD_PREFIX: &str = "SWS_";

/// Copies every `SWS_X` that has no `HMI_X` into `HMI_X`, and returns the old
/// names it copied, sorted, for the log ([`warn_old_names`]).
///
/// Call it first in `main`, before any thread starts: `set_var` is not safe
/// while another thread reads the environment.
pub fn adopt_old_names() -> Vec<String> {
    let mut adopted = Vec::new();
    for (key, value) in std::env::vars_os() {
        let Some(rest) = key.to_str().and_then(|k| k.strip_prefix(OLD_PREFIX)) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        let new = format!("{PREFIX}{rest}");
        if std::env::var_os(&new).is_none() {
            std::env::set_var(&new, value);
            adopted.push(format!("{OLD_PREFIX}{rest}"));
        }
    }
    adopted.sort();
    adopted
}

/// One warning in the log for each old name that [`adopt_old_names`] copied.
/// The value is never written: some of these variables are secrets.
pub fn warn_old_names(names: &[String]) {
    for old in names {
        let new = format!("{PREFIX}{}", &old[OLD_PREFIX.len()..]);
        tracing::warn!(
            old = %old,
            new = %new,
            "environment variable with the name before 2.29: it still works until 2.30, use the new name"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment is one for the whole process: each test uses names of
    /// its own, so the tests can run side by side.
    #[test]
    fn an_old_name_alone_arrives_under_the_new_name() {
        std::env::set_var("SWS_ENVTEST_ALONE", "uno");
        let adopted = adopt_old_names();
        assert_eq!(std::env::var("HMI_ENVTEST_ALONE").as_deref(), Ok("uno"));
        assert!(adopted.contains(&"SWS_ENVTEST_ALONE".to_string()));
    }

    #[test]
    fn with_both_names_the_new_one_wins_and_no_warning() {
        std::env::set_var("SWS_ENVTEST_BOTH", "vecchio");
        std::env::set_var("HMI_ENVTEST_BOTH", "nuovo");
        let adopted = adopt_old_names();
        assert_eq!(std::env::var("HMI_ENVTEST_BOTH").as_deref(), Ok("nuovo"));
        assert!(!adopted.contains(&"SWS_ENVTEST_BOTH".to_string()));
    }

    #[test]
    fn the_prefix_alone_is_not_a_variable() {
        std::env::set_var("SWS_", "x");
        assert!(!adopt_old_names().contains(&"SWS_".to_string()));
        assert!(std::env::var_os("HMI_").is_none());
    }
}
