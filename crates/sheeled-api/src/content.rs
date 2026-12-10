//! Content-type-complete text extraction for guardrail payloads.
//!
//! PII is PII wherever it sits in a request or response, and it does not only
//! sit in `content: "..."`. These helpers walk the shapes that carry it:
//!
//! - plain `content`/`text` strings and `{type:"text"}` parts,
//! - **attachments** — `file_data` as base64 or a `data:` URL (a CSV/PDF of
//!   customer records is the same PII as pasting the rows),
//! - **tool calls** — the `function.arguments` JSON a model emits, and the
//!   `tool` result fed back in an agent loop.
//!
//! Images are returned as a marker (see [`IMAGE_MARKER`]) rather than ignored:
//! we cannot OCR here, but silently dropping them would be the wrong default
//! for a privacy control.

/// Emitted in place of an image we cannot inspect. A deployment can detect its
/// presence as a policy signal.
pub const IMAGE_MARKER: &str = "[sheeled:image-not-inspected]";

/// Collect inspectable text from one chat message object.
pub fn collect_message_text(m: &serde_json::Value, out: &mut Vec<String>) {
    // Tool calls the assistant emitted: arguments are a JSON string that
    // routinely carries personal data.
    if let Some(calls) = m.get("tool_calls").and_then(|c| c.as_array()) {
        for call in calls {
            if let Some(args) = call
                .get("function")
                .and_then(|f| f.get("arguments"))
                .and_then(|a| a.as_str())
            {
                out.push(args.to_string());
            }
        }
    }
    // Legacy single function call.
    if let Some(args) = m
        .get("function_call")
        .and_then(|f| f.get("arguments"))
        .and_then(|a| a.as_str())
    {
        out.push(args.to_string());
    }

    match m.get("content") {
        Some(serde_json::Value::String(s)) => out.push(s.clone()),
        Some(serde_json::Value::Array(parts)) => {
            for p in parts {
                collect_content_part(p, out);
            }
        }
        _ => {}
    }
}

/// Collect inspectable text from one entry of a message's `content` array.
pub fn collect_content_part(p: &serde_json::Value, out: &mut Vec<String>) {
    match p.get("type").and_then(|t| t.as_str()) {
        Some("text") => {
            if let Some(t) = p.get("text").and_then(|t| t.as_str()) {
                out.push(t.to_string());
            }
        }
        Some("file") | Some("input_file") | Some("file_url") => {
            for key in ["file_data", "data", "url", "file_url", "text"] {
                if let Some(v) = p.get(key).and_then(|v| v.as_str()) {
                    match decode_attachment(v) {
                        Some(decoded) => out.push(decoded),
                        None => out.push(v.to_string()),
                    }
                }
            }
            if let Some(inner) = p.get("file") {
                if let Some(v) = inner.get("file_data").and_then(|v| v.as_str()) {
                    match decode_attachment(v) {
                        Some(decoded) => out.push(decoded),
                        None => out.push(v.to_string()),
                    }
                }
            }
        }
        Some("image_url") | Some("input_image") | Some("image") => {
            out.push(IMAGE_MARKER.to_string());
        }
        _ => {
            if let Some(t) = p.get("text").and_then(|t| t.as_str()) {
                out.push(t.to_string());
            }
        }
    }
}

/// Decode an attachment payload to text when it is base64 or a data URL.
/// Returns `None` when the value is already plain text (use it as-is).
pub fn decode_attachment(value: &str) -> Option<String> {
    let b64 = if let Some(rest) = value.strip_prefix("data:") {
        rest.split_once(',').map(|(_, d)| d).unwrap_or(rest)
    } else {
        value
    };
    let looks_b64 = b64.len() >= 8
        && b64
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '\n' | '\r'));
    if !looks_b64 {
        return None;
    }
    let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    let decoded = base64_decode(&cleaned)?;
    if decoded.contains(&0u8) {
        return None;
    }
    String::from_utf8(decoded).ok()
}

/// Minimal base64 decoder (standard alphabet, `=` padding). Avoids a new
/// dependency for one call site; returns `None` on malformed input.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = s.bytes().filter(|b| *b != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut buf = 0u32;
        let mut n = 0;
        for &b in chunk {
            buf = (buf << 6) | val(b)?;
            n += 1;
        }
        if n < 2 {
            return None;
        }
        buf <<= 6 * (4 - n) as u32;
        out.push((buf >> 16) as u8);
        if n >= 3 {
            out.push((buf >> 8) as u8);
        }
        if n == 4 {
            out.push(buf as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_base64_file_data() {
        // base64("NIN 13478900989")
        assert_eq!(
            decode_attachment("TklOIDEzNDc4OTAwOTg5").as_deref(),
            Some("NIN 13478900989")
        );
    }

    #[test]
    fn decodes_data_url() {
        assert_eq!(
            decode_attachment("data:text/csv;base64,TklOIDEzNDc4OTAwOTg5").as_deref(),
            Some("NIN 13478900989")
        );
    }

    #[test]
    fn plain_text_is_not_decoded() {
        assert_eq!(decode_attachment("NIN 13478900989, phone +234"), None);
    }

    #[test]
    fn collects_tool_call_arguments() {
        let m = json!({"tool_calls": [{"function": {"arguments": "{\"nin\":\"13478900989\"}"}}]});
        let mut out = Vec::new();
        collect_message_text(&m, &mut out);
        assert!(out.iter().any(|t| t.contains("13478900989")), "{out:?}");
    }

    #[test]
    fn marker_for_images() {
        let p = json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}});
        let mut out = Vec::new();
        collect_content_part(&p, &mut out);
        assert_eq!(out, vec![IMAGE_MARKER.to_string()]);
    }
}
