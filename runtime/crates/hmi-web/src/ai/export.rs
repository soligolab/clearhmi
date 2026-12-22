//! The export of a chat as JSON (01-12-2026, plan
//! `docs/archive/2026-12-01-assistente-pipe-e-foglie.md`, phase A1).
//!
//! The maintainer shares a chat with a development session. Seven screenshots
//! did not show the tool arguments, the full answers, the model or the tokens.
//! This file has all of them.
//!
//! # What stays out
//!
//! - The bytes of the images: each image block becomes a short note with its
//!   media type and its size.
//! - The secrets: the API keys that this process knows, the values of the
//!   fields with a secret name, and the texts that look like a key.

use serde_json::{json, Map, Value};

/// The version of the file format. Increase it when a field changes meaning.
pub(crate) const FORMAT_VERSION: u32 = 1;

/// What replaces a secret.
pub(crate) const REDACTED: &str = "[redacted]";

/// A field with one of these words in its name holds a secret. Only a string
/// value is replaced: `token` is also the name of the usage counters.
const SECRET_NAMES: [&str; 8] = [
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "authorization",
    "private_key",
];

/// The shortest text after `sk-` that is read as a key.
const MIN_KEY_CHARS: usize = 16;

/// The data of the export that do not come from the conversation.
pub(crate) struct Meta<'a> {
    pub sws_version: &'a str,
    /// `symbol` or `project`.
    pub scope: &'a str,
    pub conversation_id: Option<&'a str>,
    /// Model, provider, who chose it, whose key: `null` without a model.
    pub model: Value,
    /// Cost and tokens: `null` without a model.
    pub usage: Value,
    /// The system prompt as the next turn would send it.
    pub system: Vec<Value>,
    /// The keys this process knows. Each one is removed from every text.
    pub secrets: Vec<String>,
}

/// The file: metadata, system prompt and messages, without images and secrets.
pub(crate) fn conversation(messages: &[Value], meta: Meta<'_>) -> Value {
    let secrets: Vec<&str> = meta
        .secrets
        .iter()
        .map(String::as_str)
        // A short value would also remove ordinary words (`local`).
        .filter(|k| k.len() >= 8)
        .collect();
    let clean = |v: &Value| sanitize(v, &secrets);
    json!({
        "format": "sws-chat",
        "format_version": FORMAT_VERSION,
        "sws_version": meta.sws_version,
        "exported_at": chrono::Local::now().to_rfc3339(),
        "scope": meta.scope,
        "conversation_id": meta.conversation_id,
        "model": meta.model,
        "usage": clean(&meta.usage),
        "system": meta.system.iter().map(clean).collect::<Vec<_>>(),
        "messages": messages.iter().map(clean).collect::<Vec<_>>(),
    })
}

/// A copy of `v` without image bytes and without secrets.
fn sanitize(v: &Value, secrets: &[&str]) -> Value {
    match v {
        Value::String(s) => Value::String(redact(s, secrets)),
        Value::Array(a) => Value::Array(a.iter().map(|x| sanitize(x, secrets)).collect()),
        Value::Object(o) => {
            if let Some(note) = image_note(o) {
                return note;
            }
            let mut out = Map::new();
            for (k, x) in o {
                let name = k.to_ascii_lowercase();
                let secret = x.is_string() && SECRET_NAMES.iter().any(|n| name.contains(n));
                out.insert(
                    k.clone(),
                    if secret {
                        Value::String(REDACTED.into())
                    } else {
                        sanitize(x, secrets)
                    },
                );
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// An image block (`{"type":"image","source":{"type":"base64",…}}`) becomes a
/// note: the media type and the size of the image, not its bytes.
fn image_note(o: &Map<String, Value>) -> Option<Value> {
    if o.get("type").and_then(Value::as_str) != Some("image") {
        return None;
    }
    let source = o.get("source")?;
    let data = source.get("data").and_then(Value::as_str)?;
    Some(json!({
        "type": "image",
        "omitted": true,
        "media_type": source.get("media_type"),
        // Base64 has 4 characters for each 3 bytes.
        "bytes": data.len() / 4 * 3,
    }))
}

/// `s` without the known keys and without the texts that look like a key.
fn redact(s: &str, secrets: &[&str]) -> String {
    let mut out = s.to_string();
    for k in secrets {
        if out.contains(k) {
            out = out.replace(k, REDACTED);
        }
    }
    let out = redact_after(&out, "sk-", MIN_KEY_CHARS);
    redact_after(&out, "Bearer ", 1)
}

/// Replaces `prefix` and the key characters after it, when there are at least
/// `min` of them.
fn redact_after(s: &str, prefix: &str, min: usize) -> String {
    let key_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        let n = after.find(|c: char| !key_char(c)).unwrap_or(after.len());
        out.push_str(&rest[..i]);
        if n >= min {
            out.push_str(REDACTED);
        } else {
            out.push_str(&rest[i..i + prefix.len() + n]);
        }
        rest = &after[n..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(secrets: Vec<String>) -> Meta<'static> {
        Meta {
            sws_version: "2.28.0-dev.20",
            scope: "symbol",
            conversation_id: Some("c-1"),
            model: json!({ "id": "kimi-k2.7-code", "provider": "kimi", "chosen_by": "project" }),
            usage: json!({ "cost_usd": 0.12, "token": { "ingresso": 10 } }),
            system: vec![json!({ "type": "text", "text": "You are the assistant." })],
            secrets,
        }
    }

    #[test]
    fn the_file_has_the_messages_and_the_tool_calls() {
        let messages = vec![
            json!({ "role": "user", "content": [{ "type": "text", "text": "draw a TV" }] }),
            json!({ "role": "assistant", "content": [
                { "type": "tool_use", "id": "t1", "name": "disegna_simbolo", "input": { "slug": "tv" } } ] }),
            json!({ "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": "t1", "content": "ok" } ] }),
        ];
        let f = conversation(&messages, meta(Vec::new()));
        assert_eq!(f["format"], "sws-chat");
        assert_eq!(f["format_version"], FORMAT_VERSION);
        assert_eq!(f["scope"], "symbol");
        assert_eq!(f["model"]["chosen_by"], "project");
        assert_eq!(f["system"][0]["text"], "You are the assistant.");
        assert_eq!(f["messages"].as_array().unwrap().len(), 3);
        assert_eq!(f["messages"][1]["content"][0]["input"]["slug"], "tv");
        // The usage counters are numbers under `token`: they stay.
        assert_eq!(f["usage"]["token"]["ingresso"], 10);
    }

    #[test]
    fn an_image_becomes_a_note_without_its_bytes() {
        let data = "A".repeat(4000);
        let messages = vec![json!({ "role": "user", "content": [
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } },
            { "type": "tool_result", "tool_use_id": "t1", "content": [
                { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": "AAAA" } } ] },
        ] })];
        let f = conversation(&messages, meta(Vec::new()));
        let first = &f["messages"][0]["content"][0];
        assert_eq!(first["omitted"], true);
        assert_eq!(first["media_type"], "image/png");
        assert_eq!(first["bytes"], 3000);
        assert_eq!(f["messages"][0]["content"][1]["content"][0]["bytes"], 3);
        assert!(!f.to_string().contains(&"A".repeat(100)));
    }

    #[test]
    fn no_secret_is_in_the_file() {
        let key = "moonshot-0123456789abcdef";
        let messages = vec![json!({ "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "t1", "content": format!(
                "key {key}, header Authorization: Bearer abc.def-123, other sk-ant-REALKEY0123456789xyz end") },
            { "type": "tool_use", "id": "t2", "name": "x", "input": {
                "mqtt_password": "hunter22", "Api_Key": "zzz", "token": 5, "user": "mauro" } },
        ] })];
        let f = conversation(&messages, meta(vec![key.to_string(), "local".to_string()]));
        let text = f.to_string();
        for secret in [
            key,
            "abc.def-123",
            "REALKEY0123456789xyz",
            "hunter22",
            "zzz",
        ] {
            assert!(!text.contains(secret), "{secret} is in the file");
        }
        let input = &f["messages"][0]["content"][1]["input"];
        assert_eq!(input["mqtt_password"], REDACTED);
        assert_eq!(input["Api_Key"], REDACTED);
        // Not a string: a counter, not a secret.
        assert_eq!(input["token"], 5);
        assert_eq!(input["user"], "mauro");
        assert!(text.contains("end"));
    }

    #[test]
    fn a_short_text_after_sk_is_not_a_key() {
        assert_eq!(
            redact("the task-sk-1 and risk-free", &[]),
            "the task-sk-1 and risk-free"
        );
        // A short known value (`local`) must not remove ordinary words.
        let f = conversation(
            &[json!({ "role": "user", "content": "a local model" })],
            meta(vec!["local".to_string()]),
        );
        assert_eq!(f["messages"][0]["content"], "a local model");
    }
}
