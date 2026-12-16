use super::*;
use std::borrow::Cow;

#[derive(Serialize)]
pub struct Issue {
    pointer: String,
    message: String,
    keyword: String,
    constraint: Option<String>,
    hit: Hit,
}

fn resolve(open: &Open, pointer: &str) -> NodeId {
    let mut id = 0;
    for part in pointer.split('/').skip(1) {
        let key = part.replace("~1", "/").replace("~0", "~");
        let mut children = open.doc.children(id);
        let child = if open.doc.node(id).kind == Kind::Array {
            key.parse().ok().and_then(|i| children.nth(i))
        } else {
            children.find(|&i| key_value(open, i).as_deref() == Some(&key))
        };
        let Some(next) = child else { break };
        id = next;
    }
    id
}

fn validate(open: &Open, schema: &serde_json::Value) -> Result<Vec<Issue>, String> {
    // serde_json::Value would silently collapse duplicate keys, making pointers ambiguous.
    let mut keys = std::collections::HashSet::new();
    for (i, node) in open.doc.nodes.iter().enumerate() {
        if node.kind == Kind::Object {
            keys.clear();
            for id in open.doc.children(i as NodeId) {
                if let Some(key) = open.doc.key(id) {
                    if !keys.insert(jsoncore::string_value(key)) {
                        return Err("duplicateKeys".into());
                    }
                }
            }
        }
    }
    let validator = jsonschema::validator_for(schema).map_err(|e| e.to_string())?;
    let src = open.doc.src();
    let converted;
    let input = if open.doc.dialect == Dialect::Json {
        src.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(src)
    } else {
        converted = modes::schema_input(&open.doc)?;
        &converted
    };
    let data: serde_json::Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
    let mut issues = Vec::new();
    for error in validator.iter_errors(&data).take(MAX_DIAGNOSTICS_SENT) {
        let pointer = error.instance_path().to_string();
        let id = resolve(open, &pointer);
        issues.push(Issue {
            pointer,
            message: clip(error.to_string().as_bytes(), 500),
            keyword: error.kind().keyword().to_owned(),
            constraint: schema
                .pointer(&error.schema_path().to_string())
                .map(|v| clip(v.to_string().as_bytes(), 160)),
            hit: make_hit(open, id, false, member_anchor(open, id)),
        });
    }
    Ok(issues)
}

fn local_schema(path: &str) -> Result<serde_json::Value, String> {
    let builtin: &[u8] = match path {
        "store:package.json" => include_bytes!("../schemas/package.schema.json"),
        "store:tsconfig.json" => include_bytes!("../schemas/tsconfig.json"),
        "store:.babelrc" => include_bytes!("../schemas/babelrc.json"),
        "store:.eslintrc" => include_bytes!("../schemas/eslintrc.json"),
        _ => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            return serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).map_err(|e| e.to_string());
        }
    };
    // Omit optional third-party tool schemas from the offline set.
    fn local_only(node: &mut serde_json::Value) {
        match node {
            serde_json::Value::Object(o) => {
                if o.get("$ref").and_then(|v| v.as_str()).is_some_and(|s| !s.starts_with('#')) {
                    o.remove("$ref");
                }
                o.values_mut().for_each(local_only);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(local_only),
            _ => {}
        }
    }
    let mut schema = serde_json::from_slice(builtin).map_err(|e| e.to_string())?;
    local_only(&mut schema);
    Ok(schema)
}

#[tauri::command]
pub fn schema_source(path: String) -> Result<serde_json::Value, String> {
    local_schema(&path)
}

#[test]
fn offline_catalog_resolves() {
    for name in ["package.json","tsconfig.json",".babelrc",".eslintrc"] {
        let schema = local_schema(&format!("store:{name}")).unwrap();
        jsonschema::validator_for(&schema).unwrap_or_else(|e| panic!("{name} {e}"));
    }
}

// Default resolver features are disabled. A schema cannot silently download references.
#[tauri::command]
pub async fn validate_schema(
    doc: DocId,
    path: String,
    state: State<'_, AppState>,
) -> Result<Vec<Issue>, String> {
    let open = state.get(doc)?;
    tauri::async_runtime::spawn_blocking(move || {
        let schema = local_schema(&path)?;
        validate(&open, &schema)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize, PartialEq, Default)]
pub struct Query {
    node: Option<NodeId>,
    filters: HashMap<String, String>,
    sort: Option<String>,
    desc: bool,
}

pub struct Grid {
    query: Query,
    columns: Vec<String>,
    rows: Vec<(usize, NodeId)>,
}

#[derive(Serialize)]
pub struct Table {
    columns: Vec<String>,
    total: usize,
    rows: Vec<(usize, Row, Vec<Option<String>>)>,
}

fn cell(doc: &Document, id: NodeId) -> Cow<'_, str> {
    if doc.node(id).kind == Kind::String {
        jsoncore::string_value(doc.text(id))
    } else {
        String::from_utf8_lossy(doc.text(id))
    }
}

fn grid(doc: &Document, query: Query) -> Result<Grid, String> {
    let is_records = |id| {
        doc.node(id).kind == Kind::Array
            && doc
                .children(id)
                .next()
                .is_some_and(|c| doc.node(c).kind == Kind::Object)
    };
    let mut selected = query.node.filter(|&i| (i as usize) < doc.nodes.len());
    while let Some(i) = selected {
        if is_records(i) {
            break;
        }
        selected = (doc.node(i).parent != NONE).then_some(doc.node(i).parent);
    }
    let array = selected
        .or_else(|| (0..doc.nodes.len() as NodeId).find(|&id| is_records(id)))
        .ok_or("noArray")?;
    let mut columns = Vec::new();
    let mut known = std::collections::HashSet::<String>::new();
    let mut rows = Vec::new();
    let filters: HashMap<_, _> = query
        .filters
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (k.as_str(), v.to_lowercase()))
        .collect();
    for (index, record) in doc.children(array).enumerate() {
        if doc.node(record).kind != Kind::Object {
            return Err("noArray".into());
        }
        let mut hits = 0;
        let mut sort = None;
        let mut keys = std::collections::HashSet::new();
        for child in doc.children(record) {
            let key = jsoncore::string_value(doc.key(child).ok_or("noArray")?);
            if !known.contains(key.as_ref()) {
                if columns.len() >= 256 {
                    return Err("wideTable".into());
                }
                known.insert(key.to_string());
                columns.push(key.to_string());
            }
            if let Some(needle) = filters.get(key.as_ref()) {
                if cell(doc, child).to_lowercase().contains(needle) {
                    hits += 1;
                }
            }
            if query.sort.as_deref() == Some(key.as_ref()) {
                sort = Some(child);
            }
            if !keys.insert(key) {
                return Err("duplicateColumns".into());
            }
        }
        if hits == filters.len() {
            rows.push((index, record, sort));
        }
    }
    if query.sort.is_some() {
        rows.sort_by(|a, b| {
            let order = match (a.2, b.2) {
                (Some(i), Some(j)) => {
                    let numeric = |id| doc.node(id).kind == Kind::Number;
                    match (numeric(i), numeric(j)) {
                        (true, true) => jsoncore::compare_numbers(doc.text(i),doc.text(j)),
                        (false, false) => cell(doc, i).cmp(&cell(doc, j)),
                        (x, y) => y.cmp(&x),
                    }
                }
                (x, y) => x.cmp(&y),
            };
            if query.desc {
                order.reverse()
            } else {
                order
            }
        });
    }
    Ok(Grid {
        query,
        columns,
        rows: rows.into_iter().map(|(i, id, _)| (i, id)).collect(),
    })
}

fn csv_field(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

#[tauri::command]
pub async fn table(
    doc: DocId,
    query: Query,
    first: usize,
    export: Option<String>,
    state: State<'_, AppState>,
) -> Result<Table, String> {
    let open = state.get(doc)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = open.grid.lock().map_err(poisoned)?;
        if cache.as_ref().is_none_or(|g| g.query != query) {
            *cache = Some(grid(&open.doc, query)?);
        }
        let g = cache.as_ref().unwrap();
        let mut rows = Vec::new();
        let mut csv = String::new();
        let exporting = export.is_some();
        let write_line = |out: &mut String, fields: Vec<String>| {
            out.push_str(&fields.join(","));
            out.push_str("\r\n");
        };
        if exporting {
            write_line(&mut csv, g.columns.iter().map(|s| csv_field(s)).collect());
        }
        let (offset, limit) = if exporting {
            (0, g.rows.len())
        } else {
            (first, 100)
        };
        for &(index, id) in g.rows.iter().skip(offset).take(limit) {
            let fields: HashMap<_, _> = open
                .doc
                .children(id)
                .filter_map(|c| open.doc.key(c).map(|k| (jsoncore::string_value(k), c)))
                .collect();
            let values = g
                .columns
                .iter()
                .map(|k| fields.get(k.as_str()).map(|&c| cell(&open.doc, c)));
            if exporting {
                write_line(
                    &mut csv,
                    values
                        .map(|v| v.map_or_else(String::new, |s| csv_field(&s)))
                        .collect(),
                );
            } else {
                rows.push((
                    index,
                    make_row(&open, id, Some(index)),
                    values
                        .map(|v| v.map(|s| clip(s.as_bytes(), MAX_PREVIEW_BYTES)))
                        .collect(),
                ));
            }
        }
        if let Some(path) = export {
            write_atomic(std::path::Path::new(&path), csv.as_bytes()).map_err(|e| e.to_string())?;
        }
        Ok(Table {
            columns: g.columns.clone(),
            total: g.rows.len(),
            rows,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn text_diff(a: &Open, b: &Open) -> DiffResult {
    // CodeMirror uses LF internally. Normalize previews from history and Git as well.
    fn normalized(open: &Open) -> Cow<'_, str> {
        let bytes = open.doc.src();
        let text = String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes));
        if text.contains("\r\n") {
            Cow::Owned(text.replace("\r\n", "\n"))
        } else {
            text
        }
    }
    let left = normalized(a);
    let right = normalized(b);
    let diff = similar::TextDiff::configure()
        .timeout(std::time::Duration::from_secs(2))
        .diff_lines(&left, &right);
    let mut out = DiffResult {
        revisions:(a.revision,b.revision),
        rows: vec![],
        added: 0,
        removed: 0,
        changed: 0,
        ranges: vec![],
    };
    let side = |open: &Open, line: usize| {
        let offset = open.lines.range(line, 1).start as u32;
        Hit {
            id: open.doc.node_at(offset).unwrap_or(0),
            line,
            column: 0,
            path: format!("{}", line + 1),
            in_key: false,
            kind: "line",
            preview: clip(
                open.line_bytes(line)
                    .strip_suffix(b"\n")
                    .unwrap_or(open.line_bytes(line)),
                MAX_LINE_BYTES,
            ),
        }
    };
    for op in diff.ops() {
        if op.tag() == similar::DiffTag::Equal {
            continue;
        }
        let (old, new) = (op.old_range(), op.new_range());
        // The gutter only needs compact ranges, independent of the preview limit.
        out.ranges.push((new.start, new.end.max(new.start + 1)));
        let pairs = old.len().min(new.len());
        out.changed += pairs;
        out.added += new.len() - pairs;
        out.removed += old.len() - pairs;
        for i in 0..old
            .len()
            .max(new.len())
            .min(MAX_SEARCH_HITS - out.rows.len())
        {
            out.rows.push(DiffRow {
                insertion: None,
                line_insert: Some(if i >= old.len() { old.end } else { new.end }),
                kind: if i >= old.len() {
                    "added"
                } else if i >= new.len() {
                    "removed"
                } else {
                    "changed"
                },
                before: (i < old.len()).then(|| side(a, old.start + i)),
                after: (i < new.len()).then(|| side(b, new.start + i)),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_pointer_recovers_escaped_key_and_array_index() {
        let open = Open::new(br#"{"a/b~":[0,"wrong"]}"#.to_vec(), true);
        let schema = serde_json::json!({"properties":{"a/b~":{"items":{"type":"number"}}}});
        let errors = validate(&open, &schema).unwrap();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].hit.id, 3);
        assert!(validate(
            &open,
            &serde_json::json!({"$ref":"https://example.invalid/x"})
        )
        .is_err());
    }
    #[test]
    fn table_handles_sparse_rows_and_numeric_sort() {
        let doc = Document::parse(
            br#"{"rows":[{"n":10},{"n":2,"k":"abc"},{"n":7,"k":"abcd"}]}"#.to_vec(),
        );
        let g = grid(
            &doc,
            Query {
                sort: Some("n".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(g.columns, ["n", "k"]);
        assert_eq!(g.rows.iter().map(|r| r.0).collect::<Vec<_>>(), [1, 2, 0]);
        let g = grid(
            &doc,
            Query {
                filters: HashMap::from([("k".into(), "ABC".into())]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(g.rows.len(), 2);
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
    }
    #[test]
    fn numeric_sort_handles_json5_hex() {
        let doc = Document::parse_as("[{n:0x10},{n:3},{n:-0x10}]", Dialect::Json5);
        let table = grid(
            &doc,
            Query {
                sort: Some("n".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            table.rows.iter().map(|r| r.0).collect::<Vec<_>>(),
            [2, 1, 0]
        );
    }

    #[test]
    fn schema_and_table_reject_duplicate_columns() {
        let open = Open::new(br#"[{"a":1,"\u0061":2}]"#.to_vec(), true);
        assert_eq!(
            validate(&open, &serde_json::json!({})).err().as_deref(),
            Some("duplicateKeys")
        );
        assert_eq!(
            grid(&open.doc, Query::default()).err().as_deref(),
            Some("duplicateColumns")
        );
    }
    #[test]
    fn line_diff_matches_editor_line_endings() {
        let a = Open::new(b"\xEF\xBB\xBF[1,\r\n2]".to_vec(), false);
        let b = Open::new(b"[1,\n2]".to_vec(), true);
        assert!(text_diff(&a, &b).rows.is_empty());
    }
    #[test]
    fn line_diff_includes_whitespace() {
        let a = Open::new(b"[1,\n2]".to_vec(), true);
        let b = Open::new(b"[1,\n 2]".to_vec(), true);
        let d = text_diff(&a, &b);
        assert_eq!(d.changed, 1);
        assert_eq!(d.ranges, [(1, 2)]);
        assert_eq!(d.rows[0].after.as_ref().unwrap().line, 1);
    }
}
