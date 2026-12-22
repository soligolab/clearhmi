//! The units of measure of SWS: `tests/fixtures/units.json`, the same list
//! that the IDE shows in its unit menus (`editor/src/units/units.ts`).
//!
//! The runtime reads the list for two jobs: the prefix of a unit in the
//! measures of the trend (`trend_measures`), and the factor of a power or a
//! counter in the energy page (`hmi-web/src/energy`).

use serde::Deserialize;
use std::sync::OnceLock;

/// One unit: `kW` is 1000 `W`.
#[derive(Debug, Clone, Deserialize)]
pub struct Unit {
    pub symbol: String,
    pub base: String,
    pub factor: f64,
}

/// A group of the menu: power, energy, voltage…
#[derive(Debug, Clone, Deserialize)]
pub struct Group {
    pub key: String,
    pub it: String,
    pub en: String,
    pub units: Vec<Unit>,
}

#[derive(Debug, Deserialize)]
pub struct Units {
    /// The bases that take a prefix m/k/M/G/T in front of them.
    pub prefixable: Vec<String>,
    /// The bases whose integral over time is the base followed by «h».
    pub integral: Vec<String>,
    pub groups: Vec<Group>,
}

/// The list, read once.
pub fn units() -> &'static Units {
    static U: OnceLock<Units> = OnceLock::new();
    U.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../tests/fixtures/units.json"))
            .expect("tests/fixtures/units.json is not valid")
    })
}

/// The SI prefixes as a power of 1000.
pub const PREFIXES: [(&str, i32); 5] = [("m", -1), ("k", 1), ("M", 2), ("G", 3), ("T", 4)];

/// The text of a prefix power: -1 → «m», 0 → «», 2 → «M».
pub fn prefix_text(power: i32) -> &'static str {
    PREFIXES
        .iter()
        .find(|(_, p)| *p == power)
        .map(|(t, _)| *t)
        .unwrap_or("")
}

fn is_prefixable(base: &str) -> bool {
    units().prefixable.iter().any(|b| b == base)
}

/// The prefix of `unit` (as a power of 1000) and the base without it, if the
/// base takes a prefix. `None` for a unit that a prefix cannot change: «m³»,
/// «°C», «mbar», a text of the user.
pub fn split_prefix(unit: &str) -> Option<(i32, &str)> {
    if is_prefixable(unit) {
        return Some((0, unit));
    }
    let mut chars = unit.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    let (_, power) = PREFIXES.iter().find(|(t, _)| t.starts_with(first))?;
    is_prefixable(rest).then_some((*power, rest))
}

/// True if the integral of the base `base` is `base` + «h» (W → Wh).
pub fn has_h_integral(base: &str) -> bool {
    units().integral.iter().any(|b| b == base)
}

/// The unit of the list with the symbol `symbol`: first the exact symbol, then
/// the symbol without case, only if one unit only has it («kw» is kW, «mw» is
/// not MW and not mW). The spaces around `symbol` do not count.
pub fn find(symbol: &str) -> Option<&'static Unit> {
    let s = symbol.trim();
    let all = || units().groups.iter().flat_map(|g| g.units.iter());
    if let Some(u) = all().find(|u| u.symbol == s) {
        return Some(u);
    }
    let mut same = all().filter(|u| u.symbol.to_lowercase() == s.to_lowercase());
    match (same.next(), same.next()) {
        (Some(u), None) => Some(u),
        _ => None,
    }
}

/// The value of 1 `symbol` in `base`: «kW» in «W» is 1000. `None` if the unit
/// is not in the list or has another base.
pub fn factor_to(symbol: &str, base: &str) -> Option<f64> {
    find(symbol).filter(|u| u.base == base).map(|u| u.factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_valid() {
        let u = units();
        let mut seen = std::collections::HashSet::new();
        for g in &u.groups {
            assert!(!g.units.is_empty(), "{}", g.key);
            for unit in &g.units {
                assert!(seen.insert(unit.symbol.clone()), "{} twice", unit.symbol);
                assert!(unit.factor > 0.0, "{}", unit.symbol);
                assert_eq!(unit.symbol, unit.symbol.trim());
            }
        }
        // A unit written as prefix + base has the factor of its prefix.
        for unit in u.groups.iter().flat_map(|g| &g.units) {
            if let Some((p, b)) = split_prefix(&unit.symbol) {
                assert_eq!(b, unit.base, "{}", unit.symbol);
                assert_eq!(1000f64.powi(p), unit.factor, "{}", unit.symbol);
            }
        }
    }

    #[test]
    fn the_prefixes() {
        assert_eq!(split_prefix("kW"), Some((1, "W")));
        assert_eq!(split_prefix("W"), Some((0, "W")));
        assert_eq!(split_prefix("mW"), Some((-1, "W")));
        assert_eq!(split_prefix("MWh"), Some((2, "Wh")));
        assert_eq!(split_prefix("mAh"), Some((-1, "Ah")));
        assert_eq!(split_prefix("m³"), None);
        assert_eq!(split_prefix("°C"), None);
        assert_eq!(split_prefix("mbar"), None);
        assert_eq!(split_prefix("min"), None);
        assert_eq!(split_prefix("m"), Some((0, "m")));
        assert_eq!(split_prefix("mm"), Some((-1, "m")));
        assert_eq!(split_prefix(""), None);
    }

    #[test]
    fn find_without_case_only_if_one() {
        assert_eq!(find("kW").map(|u| u.factor), Some(1000.0));
        assert_eq!(find(" kW ").map(|u| u.factor), Some(1000.0));
        assert_eq!(find("kw").map(|u| u.factor), Some(1000.0));
        assert_eq!(find("MW").map(|u| u.factor), Some(1e6));
        assert_eq!(find("mW").map(|u| u.factor), Some(1e-3));
        assert!(find("mw").is_none(), "mw is MW or mW");
        assert_eq!(find("mwh").map(|u| u.symbol.as_str()), Some("MWh"));
        assert!(find("pippo").is_none());
        assert_eq!(factor_to("kWh", "Wh"), Some(1000.0));
        assert_eq!(factor_to("kVA", "W"), None);
    }
}
