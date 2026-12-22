//! `GET /api/control-panel/licenses/:doc` — the licence texts of SWS, ready to
//! read on the control panel (maintainer, 19-12-2026: «nel control panel serve
//! una sezione licenze che permetta di leggere bene i testi»). Plan
//! `docs/archive/2026-12-19-licenze-nel-pannello-di-controllo.md`, phase K2.
//!
//! Two documents: `licensing` (LICENSING.md, only the half in the panel's
//! language) and `license` (the AGPL-3.0 text, in English: the official one).
//! The third-party notices are not here: the SPA serves them as
//! `/THIRD-PARTY-NOTICES.txt` (956 KB), and the screens link to that file.
//!
//! Behind the service session, like the rest of the panel: the screens that
//! show these texts have one. The texts are public anyway: the same files are
//! in the package, and `/THIRD-PARTY-NOTICES.txt` is served with no login.
//!
//! The answer is a list of blocks (title, paragraph, list item) with the
//! Markdown already removed: the web panel and the LVGL viewer only draw them.

use axum::{
    extract::{Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path as FsPath;

/// Where the container image and the Tiny TY installer put the texts
/// (`/usr/share/hmi/licenza`).
pub fn license_dir() -> std::path::PathBuf {
    FsPath::new(hmi_core::prodotto::share_dir()).join("licenza")
}

/// The copies built into the binary: a development PC has no
/// `/usr/share/hmi/licenza`.
const LICENSE_BUILT_IN: &str = include_str!("../../../../../LICENSE");
const LICENSING_BUILT_IN: &str = include_str!("../../../../../LICENSING.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Title,
    Text,
    Item,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub kind: Kind,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct LangQuery {
    lang: Option<String>,
}

/// `[text](link)` → `text`; `**bold**` and `` `code` `` → their text.
pub fn plain_inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find("](") {
            Some(j) if !after[..j].contains('[') => {
                let tail = &after[j + 2..];
                match tail.find(')') {
                    Some(k) => {
                        out.push_str(&after[..j]);
                        rest = &tail[k + 1..];
                    }
                    None => {
                        out.push('[');
                        rest = after;
                    }
                }
            }
            _ => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// The half of LICENSING.md in `lang` (`it` or `en`), as blocks: `###` is a
/// title, `- ` a list item, the other lines join into paragraphs.
pub fn licensing_blocks(md: &str, lang: &str) -> Vec<Block> {
    let heading = if lang == "it" {
        "## Italiano"
    } else {
        "## English"
    };
    let mut lines = md.lines().skip_while(|l| l.trim() != heading).skip(1);
    let mut blocks: Vec<Block> = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, blocks: &mut Vec<Block>| {
        if !para.is_empty() {
            blocks.push(Block {
                kind: Kind::Text,
                text: plain_inline(para),
            });
            para.clear();
        }
    };
    for line in lines.by_ref() {
        let t = line.trim();
        // The other language starts, or the separator before it.
        if t == "---" || (t.starts_with("## ") && t != heading) {
            break;
        }
        if t.is_empty() {
            flush(&mut para, &mut blocks);
        } else if let Some(title) = t.strip_prefix("### ") {
            flush(&mut para, &mut blocks);
            blocks.push(Block {
                kind: Kind::Title,
                text: plain_inline(title),
            });
        } else if let Some(item) = t.strip_prefix("- ").or_else(|| numbered(t)) {
            flush(&mut para, &mut blocks);
            blocks.push(Block {
                kind: Kind::Item,
                text: plain_inline(item),
            });
        } else if line.starts_with("  ")
            && blocks.last().is_some_and(|b| b.kind == Kind::Item)
            && para.is_empty()
        {
            // The continuation of a list item.
            let last = blocks.last_mut().expect("checked");
            last.text.push(' ');
            last.text.push_str(&plain_inline(t));
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(t);
        }
    }
    flush(&mut para, &mut blocks);
    blocks
}

/// `1. text` → `1. text` kept as an item, with its number.
fn numbered(t: &str) -> Option<&str> {
    let dot = t.find(". ")?;
    t[..dot]
        .chars()
        .all(|c| c.is_ascii_digit())
        .then_some(t)
        .filter(|_| dot > 0)
}

/// The AGPL text as blocks: one per paragraph, the lines joined so the text
/// flows on any width. A short paragraph of one line («0. Definitions.»,
/// «TERMS AND CONDITIONS») is a title.
pub fn license_blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    for p in text.split("\n\n") {
        let raw: Vec<&str> = p.lines().filter(|l| !l.trim().is_empty()).collect();
        if raw.is_empty() {
            continue;
        }
        // Centred lines (the name and the version at the top, «Preamble»):
        // each one a title of its own.
        if raw.iter().all(|l| l.len() - l.trim_start().len() >= 8) {
            out.extend(raw.iter().map(|l| Block {
                kind: Kind::Title,
                text: l.trim().to_string(),
            }));
            continue;
        }
        // One space between words: the text file puts two after a full stop.
        let joined = raw
            .iter()
            .flat_map(|l| l.split_whitespace())
            .collect::<Vec<_>>()
            .join(" ");
        let kind = if raw.len() == 1 && joined.len() <= 60 {
            Kind::Title
        } else {
            Kind::Text
        };
        out.push(Block { kind, text: joined });
    }
    out
}

/// The text of `file`: the installed copy, or the one in the binary.
fn read(dir: &FsPath, file: &str, built_in: &'static str) -> (String, String) {
    let path = dir.join(file);
    match std::fs::read_to_string(&path) {
        Ok(t) => (t, path.display().to_string()),
        Err(_) => (built_in.to_string(), "built-in".to_string()),
    }
}

/// The answer for `doc` in `lang`, read from `dir`. `None`: no such document.
pub fn document(dir: &FsPath, doc: &str, lang: &str) -> Option<serde_json::Value> {
    let lang = if lang == "it" { "it" } else { "en" };
    let (blocks, source) = match doc {
        "licensing" => {
            let (t, src) = read(dir, "LICENSING.md", LICENSING_BUILT_IN);
            (licensing_blocks(&t, lang), src)
        }
        "license" => {
            let (t, src) = read(dir, "LICENSE", LICENSE_BUILT_IN);
            (license_blocks(&t), src)
        }
        _ => return None,
    };
    Some(json!({ "doc": doc, "lang": lang, "source": source, "blocks": blocks }))
}

pub async fn licenses(Path(doc): Path<String>, Query(q): Query<LangQuery>) -> Response {
    let lang = q.lang.as_deref().unwrap_or("en");
    match document(&license_dir(), &doc, lang) {
        Some(v) => Json(v).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "unknown document: licensing or license" })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(b: &[Block], kind: Kind) -> Vec<String> {
        b.iter()
            .filter(|x| x.kind == kind)
            .map(|x| x.text.clone())
            .collect()
    }

    #[test]
    fn inline_markdown_goes() {
        assert_eq!(
            plain_inline("Il testo completo è in [`LICENSE`](LICENSE)."),
            "Il testo completo è in LICENSE."
        );
        assert_eq!(
            plain_inline("**gratis** e `AGPL-3.0-only`"),
            "gratis e AGPL-3.0-only"
        );
        assert_eq!(plain_inline("a [b] c"), "a [b] c");
    }

    #[test]
    fn licensing_takes_one_language() {
        let it = licensing_blocks(LICENSING_BUILT_IN, "it");
        let en = licensing_blocks(LICENSING_BUILT_IN, "en");
        assert!(texts(&it, Kind::Title).contains(&"Con l'AGPL: gratis, per tutti".to_string()));
        assert!(texts(&en, Kind::Title).contains(&"Under the AGPL: free, for everyone".to_string()));
        // No English in the Italian half, no Italian in the English one.
        assert!(!it.iter().any(|b| b.text.contains("free of charge")));
        assert!(!en.iter().any(|b| b.text.contains("gratis.")));
        // The Markdown is gone.
        for b in it.iter().chain(&en) {
            assert!(
                !b.text.contains("**") && !b.text.contains('`') && !b.text.contains("]("),
                "{b:?}"
            );
        }
    }

    #[test]
    fn licensing_items_keep_their_continuation() {
        let it = licensing_blocks(LICENSING_BUILT_IN, "it");
        let items = texts(&it, Kind::Item);
        let first = items
            .iter()
            .find(|t| t.starts_with("se distribuisce ClearHMI"))
            .expect("item");
        assert!(first.contains("codice sorgente completo"), "{first}");
        assert!(items.iter().any(|t| t.starts_with("1. GNU Affero")));
    }

    #[test]
    fn license_flows_in_paragraphs() {
        let b = license_blocks(LICENSE_BUILT_IN);
        assert_eq!(b[0].text, "GNU AFFERO GENERAL PUBLIC LICENSE");
        assert_eq!(b[0].kind, Kind::Title);
        assert!(texts(&b, Kind::Title).contains(&"0. Definitions.".to_string()));
        assert!(texts(&b, Kind::Title).contains(&"TERMS AND CONDITIONS".to_string()));
        // A paragraph is one line now, with one space between words.
        assert!(b
            .iter()
            .all(|x| !x.text.contains('\n') && !x.text.contains("  ")));
        assert!(b.len() > 100);
    }

    #[test]
    fn the_installed_copy_comes_first() {
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(
            dir.path().join("LICENSE"),
            "ONE TITLE\n\nA first\nparagraph.\n",
        )
        .expect("write");
        let v = document(dir.path(), "license", "it").expect("doc");
        assert_eq!(
            v["source"],
            dir.path().join("LICENSE").display().to_string()
        );
        assert_eq!(v["blocks"][1]["text"], "A first paragraph.");
        let v = document(dir.path(), "licensing", "it").expect("doc");
        assert_eq!(v["source"], "built-in");
        assert_eq!(v["lang"], "it");
        assert!(document(dir.path(), "third-party", "it").is_none());
    }
}
