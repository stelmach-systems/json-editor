//! On-demand, local previews. No network, clipboard, history or document writes.
use super::*;
use base64::{engine::general_purpose as b64, Engine};

const LIMIT: usize = 1024 * 1024;

#[derive(Serialize, Debug)]
pub struct Preview {
    value: String,
    json: Option<String>,
    header: Option<String>,
    claims: Option<String>,
    decoded: Option<String>,
    binary: Option<usize>,
}

// Avoid a JS number round trip and preserve duplicate members.
fn pretty(text: &str, object_only: bool) -> Option<String> {
    let source = text.trim();
    if !(source.starts_with('{') || !object_only && source.starts_with('[')) {
        return None;
    }
    let doc = Document::parse(source);
    if !doc.is_valid() {
        return None;
    }
    let bytes = jsoncore::format_limited(&doc, Style::Pretty("  "), "", 2 * LIMIT)
        .unwrap_or_else(|| source.as_bytes().to_vec());
    String::from_utf8(bytes).ok()
}

fn jwt(token: &str) -> Option<(String, String)> {
    let mut parts = token.split('.');
    let header = parts.next()?;
    let payload = parts.next()?;
    let signature = parts.next()?;
    if parts.next().is_some()
        || !signature
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return None;
    }
    let object = |part| {
        let bytes = b64::URL_SAFE_NO_PAD.decode(part).ok()?;
        pretty(std::str::from_utf8(&bytes).ok()?, true)
    };
    Some((object(header)?, object(payload)?))
}

fn preview(doc: &Document, id: NodeId) -> Result<Preview, String> {
    let node = doc.nodes.get(id as usize).ok_or("treeBusy")?;
    if !matches!(node.kind, Kind::String | Kind::Number) {
        return Err("selectValue".into());
    }
    let raw = doc.text(id);
    if raw.len() > LIMIT {
        return Err("previewLimit".into());
    }
    let value = if node.kind == Kind::String {
        jsoncore::string_value(raw).into_owned()
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    let mut result = Preview {
        value,
        json: None,
        header: None,
        claims: None,
        decoded: None,
        binary: None,
    };
    if node.kind == Kind::Number {
        return Ok(result);
    }
    let text = result.value.trim();
    if let Some((header, claims)) = jwt(text) {
        result.header = Some(header);
        result.claims = Some(claims);
    } else if let Some(json) = pretty(text, false) {
        result.json = Some(json);
    } else if !text.is_empty() {
        let encoded: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let data = [
            b64::STANDARD,
            b64::STANDARD_NO_PAD,
            b64::URL_SAFE,
            b64::URL_SAFE_NO_PAD,
        ]
        .iter()
        .find_map(|e| e.decode(&encoded).ok());
        if let Some(bytes) = data {
            if let Ok(s) = std::str::from_utf8(&bytes) {
                if !s
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
                {
                    result.json = pretty(s, false);
                    result.decoded = Some(s.to_owned());
                    return Ok(result);
                }
            }
            result.binary = Some(bytes.len());
            result.decoded = Some(
                bytes
                    .iter()
                    .take(128)
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn inspect_value(
    doc: DocId,
    revision: u32,
    node: NodeId,
    state: State<'_, AppState>,
) -> Result<Preview, String> {
    let open = state.get(doc)?;
    if open.revision != revision {
        return Err("treeBusy".into());
    }
    tauri::async_runtime::spawn_blocking(move || preview(&open.doc, node))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn inspect(s: &str) -> Preview {
        preview(&Document::parse(serde_json::to_string(s).unwrap()), 0).unwrap()
    }
    #[test]
    fn embedded_json_keeps_spelling() {
        let result = inspect(r#"{"k":9007199254740993,"k":1.00}"#);
        assert_eq!(
            result.json.unwrap(),
            "{\n  \"k\": 9007199254740993,\n  \"k\": 1.00\n}"
        );
        assert!(inspect("[1,]").json.is_none());
        assert_eq!(
            preview(&Document::parse_as("{x:'[1,2]'}", Dialect::Json5), 1)
                .unwrap()
                .json
                .unwrap(),
            "[\n  1,\n  2\n]"
        );
    }
    #[test]
    fn base64_unicode_and_binary() {
        assert_eq!(inspect("8J+a\ngA==").decoded.unwrap(), "🚀");
        assert_eq!(inspect("_wA").binary, Some(2));
        assert!(inspect("%%%").decoded.is_none());
        assert!(inspect("e30=").json.is_some());
    }
    #[test]
    fn jwt_needs_two_json_objects() {
        let token = format!(
            "e30.{}.AA",
            b64::URL_SAFE_NO_PAD.encode(r#"{"name":"Zoë"}"#)
        );
        let p = inspect(&token);
        assert_eq!(p.header.unwrap(), "{}");
        assert!(p.claims.unwrap().contains("Zoë"));
        assert!(inspect("e30.W10.AA").claims.is_none());
        assert!(inspect("e30.e30.AA.BB").claims.is_none());
    }
    #[test]
    fn bounded_and_scalar_only() {
        assert_eq!(
            preview(&Document::parse("[]"), 0).unwrap_err(),
            "selectValue"
        );
        assert_eq!(
            preview(
                &Document::parse(serde_json::to_string(&"x".repeat(LIMIT)).unwrap()),
                0
            )
            .unwrap_err(),
            "previewLimit"
        );
        assert_eq!(
            preview(&Document::parse("1700000000"), 0).unwrap().value,
            "1700000000"
        );
    }
}
