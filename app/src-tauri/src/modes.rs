use super::*;

pub fn for_path(path: &str) -> Dialect {
    Dialect::from_name(
        std::path::Path::new(path)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default(),
    )
}

// Reindex the original buffer without writing to disk or changing the saved
// state. Keep byte-based undo history independent of the selected grammar.
#[tauri::command]
pub async fn set_dialect(
    doc: DocId,
    revision: u32,
    dialect: String,
    state: State<'_, AppState>,
) -> Result<DocInfo, String> {
    let old = state.get(doc)?;
    if !old.editable && Dialect::from_name(&dialect).source_only() {
        return Err("invalidTarget".into());
    }
    if old.revision != revision {
        return Err("treeBusy".into());
    }
    let start = Instant::now();
    let next = tauri::async_runtime::spawn_blocking(move || {
        let mut next = Open::parse(
            old.doc.src().to_vec(),
            old.editable,
            Dialect::from_name(&dialect),
        );
        next.tree_editable = old.tree_editable;
        next.state_id = old.state_id;
        next.history = old.history.clone();
        Arc::new(next)
    })
    .await
    .map_err(|e| e.to_string())?;
    let meta = {
        let mut docs = state.docs.write().map_err(poisoned)?;
        let entry = docs.get_mut(&doc).ok_or("treeBusy")?;
        if entry.open.revision != revision {
            return Err("treeBusy".into());
        }
        entry.open = next.clone();
        entry.meta.clone()
    };
    Ok(doc_info(
        doc,
        &next,
        &meta,
        start.elapsed().as_secs_f64() * 1000.0,
    ))
}

// A strict, temporary representation for JSON Schema. Never use it to save
// or format the source. Non-finite numbers have no JSON equivalent.
pub fn schema_input(doc: &Document) -> Result<Vec<u8>, String> {
    if !doc.is_valid() {
        return Err("invalidDocument".into());
    }
    let mut out = Vec::with_capacity(doc.src().len());
    let mut stack: Vec<(u32, u8)> = Vec::new();
    for (i, node) in doc.nodes.iter().enumerate() {
        let id = i as NodeId;
        while stack.last().is_some_and(|(next, _)| *next <= id) {
            out.push(stack.pop().unwrap().1);
        }
        if node.parent != NONE && id != node.parent + 1 {
            out.push(b',');
        }
        if let Some(key) = doc.key(id) {
            serde_json::to_writer(&mut out, &jsoncore::string_value(key))
                .map_err(|e| e.to_string())?;
            out.push(b':');
        }
        match node.kind {
            Kind::Array | Kind::Object => {
                let (open, close) = if node.kind == Kind::Array {
                    (b'[', b']')
                } else {
                    (b'{', b'}')
                };
                out.push(open);
                stack.push((node.next, close));
            }
            Kind::String if doc.dialect == Dialect::Json5 => {
                serde_json::to_writer(&mut out, &jsoncore::string_value(doc.text(id)))
                    .map_err(|e| e.to_string())?;
            }
            Kind::Number if !jsoncore::is_json_number(doc.text(id)) => {
                let s = std::str::from_utf8(doc.text(id)).map_err(|e| e.to_string())?;
                let body = s.trim_start_matches(['+', '-']);
                if s.starts_with('-') {
                    out.push(b'-');
                }
                if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
                    let n = u128::from_str_radix(hex, 16).map_err(|_| "schemaNumber")?;
                    out.extend_from_slice(n.to_string().as_bytes());
                } else {
                    if matches!(body, "NaN" | "Infinity") {
                        return Err("schemaNumber".into());
                    }
                    let (mantissa, exp) =
                        body.split_at(body.find(['e', 'E']).unwrap_or(body.len()));
                    if mantissa.starts_with('.') {
                        out.push(b'0');
                    }
                    out.extend_from_slice(mantissa.as_bytes());
                    if mantissa.ends_with('.') {
                        out.push(b'0');
                    }
                    out.extend_from_slice(exp.as_bytes());
                }
            }
            _ => out.extend_from_slice(doc.text(id)),
        }
    }
    while let Some((_, close)) = stack.pop() {
        out.push(close);
    }
    Ok(out)
}

/// Only infer a relaxed grammar on extensionless or unknown text files.
/// A named .json always stays strict so syntax mistakes remain visible.
pub fn detect(bytes: &[u8]) -> Dialect {
    if Document::parse(bytes).is_valid() {
        return Dialect::Json;
    }
    if bytes
        .split(|&b| b == b'\n')
        .filter(|s| !s.is_empty())
        .take(2)
        .count()
        == 2
        && Document::parse_as(bytes, Dialect::Jsonl).is_valid()
    {
        return Dialect::Jsonl;
    }
    [Dialect::Jsonc, Dialect::Json5]
        .into_iter()
        .find(|&d| Document::parse_as(bytes, d).is_valid())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_formats_preserve_the_exact_input_without_json_tokens() {
        for name in ["a.yml", "a.YAML", "a.xml", "a.toml"] {
            let mode = for_path(name);
            let d = Document::parse_as("# title\nvalue = 1", mode);
            assert!(mode.source_only());
            assert!(d.nodes.is_empty() && d.diagnostics.is_empty());
            assert!(schema_input(&d).is_err());
            assert_eq!(d.src(), b"# title\nvalue = 1");
        }
    }

    #[test]
    fn detect_by_extension_and_validate_separate_representation() {
        assert_eq!(for_path("data.NDJSON"), Dialect::Jsonl);
        assert_eq!(for_path("user.JSONC"), Dialect::Jsonc);
        assert_eq!(for_path("x.json5.txt"), Dialect::Json);
        let doc = Document::parse_as(
            "{key:[0xff, +.5, 1.e2,'test',],//comment\n}",
            Dialect::Json5,
        );
        let json =
            serde_json::from_slice::<serde_json::Value>(&schema_input(&doc).unwrap()).unwrap();
        assert_eq!(json, serde_json::json!({"key":[255,0.5,100.0,"test"]}));
        let doc = Document::parse_as("1\n[2]\ntrue", Dialect::Jsonl);
        assert_eq!(schema_input(&doc).unwrap(), b"[1,[2],true]");
        assert!(schema_input(&Document::parse_as("NaN", Dialect::Json5)).is_err());
    }
}
