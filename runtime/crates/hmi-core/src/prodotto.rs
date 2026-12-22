//! The product name, from `product.env` at the repo root (plan
//! docs/plans/2026-12-20-rinomina-clearhmi.md, B1). It is read at compile time:
//! a future rename changes one file, never the code.

use std::sync::OnceLock;

/// The text of `product.env`, compiled into the binary.
const PRODUCT_ENV: &str = include_str!("../../../../product.env");

/// The value of `KEY=value` in `product.env`, or `None`.
fn value(key: &str) -> Option<&'static str> {
    PRODUCT_ENV.lines().find_map(|r| {
        r.strip_prefix(key)
            .and_then(|r| r.strip_prefix('='))
            .map(str::trim)
    })
}

/// The public name of the product (`PRODUCT_NAME`, today «ClearHMI»).
pub fn product_name() -> &'static str {
    static NAME: OnceLock<&'static str> = OnceLock::new();
    NAME.get_or_init(|| value("PRODUCT_NAME").unwrap_or("ClearHMI"))
}

/// The technical name (`PRODUCT_ID`, today «clearhmi»): binaries, images,
/// services. Step B2 of the rename.
pub fn product_id() -> &'static str {
    static ID: OnceLock<&'static str> = OnceLock::new();
    ID.get_or_init(|| value("PRODUCT_ID").unwrap_or("clearhmi"))
}

/// The name of a part of the product: `part_name("runtime")` is
/// «clearhmi-runtime», the binary, the image and the container of the runtime.
pub fn part_name(part: &str) -> String {
    format!("{}-{part}", product_id())
}

/// The folder name on the devices (`PRODUCT_DIR`, today «hmi»). Step B3 of
/// the rename: the paths below come from it, never from a literal.
pub fn product_dir() -> &'static str {
    static DIR: OnceLock<&'static str> = OnceLock::new();
    DIR.get_or_init(|| value("PRODUCT_DIR").unwrap_or("hmi"))
}

/// A path made once from `PRODUCT_DIR`, kept for the whole run.
macro_rules! product_path {
    ($(#[$doc:meta])* $name:ident, $fmt:literal) => {
        $(#[$doc])*
        pub fn $name() -> &'static str {
            static P: OnceLock<String> = OnceLock::new();
            P.get_or_init(|| format!($fmt, product_dir()))
        }
    };
}

product_path!(
    /// The root of the runtime in the container: `--config`, `--projects-root`,
    /// templates, catalogue and SPA are below it (`/var/hmi`).
    container_dir,
    "/var/{}"
);
product_path!(
    /// The data of a panel with containers, on the host (`/data/user/hmi`):
    /// the default of `install-container.sh --data`.
    host_data_dir,
    "/data/user/{}"
);
product_path!(
    /// Read-only files of the product: licence, quadlet templates (`/usr/share/hmi`).
    share_dir,
    "/usr/share/{}"
);
product_path!(
    /// Configuration of a native installation: env files, fonts (`/etc/hmi`).
    etc_dir,
    "/etc/{}"
);
product_path!(
    /// Data of a native installation (`/var/lib/hmi`).
    state_dir,
    "/var/lib/{}"
);

/// The data folder of a panel with containers until 2.28. The update moves it
/// to [`host_data_dir`] and leaves a link here until 2.30; step B5 removes it.
pub const HOST_DATA_DIR_BEFORE: &str = "/data/user/sws";

/// A path below [`container_dir`]: `container_path("config")` is `/var/hmi/config`.
/// It leaks a few bytes per call: for the clap defaults, read once at start.
pub fn container_path(sub: &str) -> &'static str {
    Box::leak(format!("{}/{sub}", container_dir()).into_boxed_str())
}

/// `{{product}}` in a text of the language files becomes the product name,
/// as `defaultVariables` does in the IDE.
pub fn with_product(text: &str) -> String {
    text.replace("{{product}}", product_name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_comes_from_product_env() {
        assert!(!product_name().is_empty());
        assert!(PRODUCT_ENV.contains(&format!("PRODUCT_NAME={}", product_name())));
    }

    #[test]
    fn the_device_paths_come_from_product_dir() {
        assert!(PRODUCT_ENV.contains(&format!("PRODUCT_DIR={}", product_dir())));
        let d = product_dir();
        assert_eq!(container_dir(), format!("/var/{d}"));
        assert_eq!(host_data_dir(), format!("/data/user/{d}"));
        assert_eq!(share_dir(), format!("/usr/share/{d}"));
        assert_eq!(etc_dir(), format!("/etc/{d}"));
        assert_eq!(state_dir(), format!("/var/lib/{d}"));
        assert_eq!(container_path("config"), format!("/var/{d}/config"));
    }

    #[test]
    fn the_parts_take_the_technical_name() {
        assert!(PRODUCT_ENV.contains(&format!("PRODUCT_ID={}", product_id())));
        let id = product_id();
        assert!(
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        );
        assert_eq!(part_name("runtime"), format!("{id}-runtime"));
    }

    #[test]
    fn the_placeholder_becomes_the_name() {
        assert_eq!(
            with_product("{{product}} is on"),
            format!("{} is on", product_name())
        );
        assert_eq!(with_product("no name"), "no name");
    }
}
