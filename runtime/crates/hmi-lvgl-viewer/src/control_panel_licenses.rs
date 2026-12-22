//! The Licenses section of the control panel (19-12-2026, plan
//! `docs/archive/2026-12-19-licenze-nel-pannello-di-controllo.md`, phase K4).
//! Pure, so the tests need no screen; `lvgl_control_panel` only draws.
//!
//! Two texts come from `GET /api/control-panel/licenses/:doc`, in blocks: the
//! licensing of SWS in the panel's language, and the AGPL-3.0. The third-party
//! notices (956 KB) do not fit the memory of a Tiny TY: a QR code points a
//! phone to `/THIRD-PARTY-NOTICES.txt` on the device (maintainer, 19-12-2026).

use crate::control_panel::Card;
use serde::Deserialize;

/// The path the SPA serves the third-party notices at, with no login.
pub const THIRD_PARTY_PATH: &str = "/THIRD-PARTY-NOTICES.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Doc {
    /// LICENSING.md: the two licences of SWS.
    #[default]
    Licensing,
    /// The AGPL-3.0 text.
    License,
    /// The QR code to the third-party notices: nothing to fetch.
    ThirdParty,
}

impl Doc {
    /// The document of the API, `None` for the QR code.
    pub fn api_id(self) -> Option<&'static str> {
        match self {
            Doc::Licensing => Some("licensing"),
            Doc::License => Some("license"),
            Doc::ThirdParty => None,
        }
    }

    /// The word of the button (`controlPanel.<key>`).
    pub fn word(self) -> &'static str {
        match self {
            Doc::Licensing => "licensesSws",
            Doc::License => "licensesAgpl",
            Doc::ThirdParty => "licensesThirdParty",
        }
    }

    pub const ALL: [Doc; 3] = [Doc::Licensing, Doc::License, Doc::ThirdParty];
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Block {
    pub kind: String,
    pub text: String,
}

/// A text as it came, with what was asked: a change of language asks again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub doc: Doc,
    pub lang: &'static str,
    pub blocks: Vec<Block>,
}

/// The blocks of an answer of the API; an answer of another shape gives none.
pub fn blocks(v: &serde_json::Value) -> Vec<Block> {
    v.get("blocks")
        .cloned()
        .and_then(|b| serde_json::from_value(b).ok())
        .unwrap_or_default()
}

/// What a line shows: a list item with its bullet, a numbered item as it is.
pub fn shown(b: &Block) -> String {
    if b.kind == "item" && !b.text.starts_with(|c: char| c.is_ascii_digit()) {
        format!("•  {}", b.text)
    } else {
        b.text.clone()
    }
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host == "::1" || host == "[::1]" || host.starts_with("127.")
}

/// The address a phone on the device's network opens for the third-party
/// notices: the scheme and the port the viewer uses, and the device's IPv4
/// address (the first connected card). The viewer speaks to the runtime on
/// the loopback, which means nothing to a phone. `None`: no IPv4 address.
pub fn third_party_url(base_url: &str, cards: &[Card]) -> Option<String> {
    let (scheme, rest) = base_url.split_once("://")?;
    let authority = rest.split('/').next().unwrap_or("");
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !h.ends_with(':') => (h, Some(p)),
        _ => (authority, None),
    };
    let host = if is_loopback(host) || host.is_empty() {
        cards
            .iter()
            .filter(|c| c.state == "connected")
            .flat_map(|c| c.addresses.iter())
            .map(|a| a.split('/').next().unwrap_or(a))
            .find(|a| crate::control_panel::is_ipv4(a))?
            .to_string()
    } else {
        host.to_string()
    };
    Some(match port {
        Some(p) => format!("{scheme}://{host}:{p}{THIRD_PARTY_PATH}"),
        None => format!("{scheme}://{host}{THIRD_PARTY_PATH}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, state: &str, addresses: &[&str]) -> Card {
        Card {
            name: name.into(),
            state: state.into(),
            mac: None,
            addresses: addresses.iter().map(|a| a.to_string()).collect(),
            addresses6: vec![],
            gateway: None,
            dns: vec![],
            method: None,
        }
    }

    #[test]
    fn the_qr_points_to_the_device_address() {
        let cards = [
            card("wlan0", "disconnected", &["10.0.0.5/24"]),
            card("eth0", "connected", &["10.0.1.223/24"]),
        ];
        assert_eq!(
            third_party_url("http://127.0.0.1:7443", &cards).as_deref(),
            Some("http://10.0.1.223:7443/THIRD-PARTY-NOTICES.txt")
        );
        assert_eq!(
            third_party_url("https://localhost:7443/", &cards).as_deref(),
            Some("https://10.0.1.223:7443/THIRD-PARTY-NOTICES.txt")
        );
    }

    #[test]
    fn a_viewer_on_another_host_keeps_that_host() {
        assert_eq!(
            third_party_url("https://10.0.1.204:7443", &[]).as_deref(),
            Some("https://10.0.1.204:7443/THIRD-PARTY-NOTICES.txt")
        );
    }

    #[test]
    fn no_ipv4_no_qr() {
        let cards = [card("eth0", "connected", &[])];
        assert_eq!(third_party_url("http://127.0.0.1:7443", &cards), None);
        assert_eq!(third_party_url("nonsense", &cards), None);
    }

    #[test]
    fn blocks_and_bullets() {
        let v = serde_json::json!({ "blocks": [
            { "kind": "title", "text": "T" },
            { "kind": "item", "text": "a rule" },
            { "kind": "item", "text": "1. GNU Affero" },
        ]});
        let b = blocks(&v);
        assert_eq!(b.len(), 3);
        assert_eq!(shown(&b[1]), "•  a rule");
        assert_eq!(shown(&b[2]), "1. GNU Affero");
        assert!(blocks(&serde_json::json!({ "error": "x" })).is_empty());
        assert_eq!(Doc::ThirdParty.api_id(), None);
    }
}
