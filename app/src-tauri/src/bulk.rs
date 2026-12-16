//! Lossless operations on source spans. The same plan drives preview,
//! CodeMirror transactions and native large-file undo.
use super::*;
use std::collections::HashSet;
use tree_edit::{ByteEdit, Plan};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Operation {
    SortKeys {
        node: NodeId,
        desc: bool,
    },
    SortArray {
        node: NodeId,
        field: String,
        desc: bool,
    },
    Unique {
        node: NodeId,
    },
    StripNull {
        node: NodeId,
    },
    Replace {
        query: String,
        replacement: String,
        regex: bool,
        sensitive: bool,
        scope: String,
        selection: Option<[usize; 2]>,
        single: Option<usize>,
    },
}

fn compare(doc: &Document, a: Option<NodeId>, b: Option<NodeId>) -> std::cmp::Ordering {
    let (Some(i), Some(j)) = (a, b) else {
        return b.cmp(&a);
    };
    match (doc.node(i).kind, doc.node(j).kind) {
        (Kind::Number, Kind::Number) => jsoncore::compare_numbers(doc.text(i), doc.text(j)),
        (Kind::String, Kind::String) => {
            jsoncore::string_value(doc.text(i)).cmp(&jsoncore::string_value(doc.text(j)))
        }
        (x, y) => (x as u8)
            .cmp(&(y as u8))
            .then_with(|| doc.text(i).cmp(doc.text(j))),
    }
}

fn arrange(doc: &Document, node: NodeId, op: &Operation) -> Result<Plan, String> {
    let n = doc.nodes.get(node as usize).ok_or("treeBusy")?;
    let object = n.kind == Kind::Object;
    if !(object || n.kind == Kind::Array) {
        return Err("invalidTarget".into());
    }
    let old: Vec<_> = doc.children(node).collect();
    let mut ids = old.clone();
    match op {
        Operation::SortKeys { desc, .. } if object => {
            if !*desc {
                ids.sort_by_cached_key(|&id| {
                    jsoncore::string_value(doc.key(id).unwrap_or_default())
                });
            } else {
                ids.sort_by_cached_key(|&id| {
                    std::cmp::Reverse(jsoncore::string_value(doc.key(id).unwrap_or_default()))
                });
            }
        }
        Operation::SortArray { field, desc, .. } if !object => {
            let mut rows: Vec<_> = ids
                .iter()
                .map(|&id| {
                    let key = if field.is_empty() {
                        Some(id)
                    } else {
                        doc.children(id).find(|&k| {
                            doc.key(k)
                                .is_some_and(|s| jsoncore::string_value(s) == field.as_str())
                        })
                    };
                    (id, key)
                })
                .collect();
            rows.sort_by(|a, b| {
                if *desc {
                    compare(doc, b.1, a.1)
                } else {
                    compare(doc, a.1, b.1)
                }
            });
            ids = rows.into_iter().map(|row| row.0).collect();
        }
        Operation::Unique { .. } if !object => {
            let mut seen = HashSet::new();
            ids.retain(|&id| seen.insert(doc.text(id)));
        }
        Operation::StripNull { .. } => ids.retain(|&id| doc.node(id).kind != Kind::Null),
        _ => return Err("invalidTarget".into()),
    }
    let mut edits = vec![];
    if old != ids {
        if ids.len() < old.len() {
            let kept: HashSet<_> = ids.into_iter().collect();
            let removed: Vec<_> = old.into_iter().filter(|id| !kept.contains(id)).collect();
            edits = tree_edit::removals(doc, node, &removed);
        } else {
            // Keep each separator in place, moving the entire key:value token.
            let first = member_anchor_doc(doc, old[0]);
            let end = doc.node(*old.last().unwrap()).end as usize;
            let mut out = Vec::with_capacity(end - first);
            for (i, &id) in ids.iter().enumerate() {
                if i > 0 {
                    out.extend_from_slice(
                        &doc.src()
                            [doc.node(old[i - 1]).end as usize..member_anchor_doc(doc, old[i])],
                    );
                }
                out.extend_from_slice(
                    &doc.src()[member_anchor_doc(doc, id)..doc.node(id).end as usize],
                );
            }
            edits.push(ByteEdit {
                start: first,
                end,
                insert: String::from_utf8(out).map_err(|_| "invalidValue")?,
            });
        }
    }
    Ok(Plan {
        edits,
        focus: Some(node),
    })
}

fn member_anchor_doc(doc: &Document, id: NodeId) -> usize {
    let n = doc.node(id);
    n.start.min(n.key_start) as usize
}

pub fn plan(doc: &Document, op: &Operation) -> Result<Plan, String> {
    let Operation::Replace {
        query,
        replacement,
        regex,
        sensitive,
        scope,
        selection,
        single,
    } = op
    else {
        return arrange(
            doc,
            match op {
                Operation::SortKeys { node, .. }
                | Operation::SortArray { node, .. }
                | Operation::Unique { node }
                | Operation::StripNull { node } => *node,
                _ => unreachable!(),
            },
            op,
        );
    };
    let mut edits = vec![];
    if query.is_empty() {
        return Ok(Plan { edits, focus: None });
    }
    let pattern = if *regex {
        query.clone()
    } else {
        regex::escape(query)
    };
    let re = regex::RegexBuilder::new(&pattern)
        .case_insensitive(!sensitive)
        .multi_line(true)
        .size_limit(2 << 20)
        .build()
        .map_err(|_| "invalidRegex")?;
    let text = std::str::from_utf8(doc.src()).map_err(|_| "invalidValue")?;
    let [lo, hi] = selection.unwrap_or([0, text.len()]);
    let mut output_size = 0usize;
    let mut index = 0;
    let mut visit = |start: usize, end: usize| -> Result<(), String> {
        let from = start.max(lo);
        let Some(part) = text.get(from..end.min(hi)) else {
            return Ok(());
        };
        for caps in re.captures_iter(part) {
            let hit = caps.get(0).unwrap();
            index += 1;
            if single.is_some_and(|i| i + 1 != index) {
                continue;
            }
            if edits.len() >= 100_000 {
                return Err("selectionLimit".into());
            }
            let mut insert = String::new();
            if *regex {
                caps.expand(replacement, &mut insert);
            } else {
                insert.push_str(replacement);
            }
            output_size += insert.len();
            if output_size > 32 << 20 {
                return Err("tooLarge".into());
            }
            edits.push(ByteEdit {
                start: from + hit.start(),
                end: from + hit.end(),
                insert,
            });
        }
        Ok(())
    };
    if scope == "all" {
        visit(0, text.len())?;
    } else {
        for (i, n) in doc.nodes.iter().enumerate() {
            if scope == "keys" {
                if let Some(key) = doc.key(i as u32) {
                    visit(n.key_start as usize, n.key_start as usize + key.len())?;
                }
            } else if !matches!(n.kind, Kind::Array | Kind::Object) {
                visit(n.start as usize, n.end as usize)?;
            }
        }
    }
    Ok(Plan { edits, focus: None })
}

#[derive(Serialize)]
pub struct Sample {
    count: usize,
    rows: Vec<(usize, usize, String, String)>,
    valid: bool,
    protected: bool,
}

#[tauri::command]
pub async fn preview_bulk(
    doc: DocId,
    revision: u32,
    operation: Operation,
    state: State<'_, AppState>,
) -> Result<Sample, String> {
    let open = state.get(doc)?;
    if open.revision != revision {
        return Err("treeBusy".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let d = &open.doc;
        let p = plan(d, &operation)?;
        let rows = p
            .edits
            .iter()
            .take(100)
            .map(|e| {
                let (line, col) = open.lines.line_col(e.start as u32);
                (
                    line,
                    if open.editable {
                        open.column16(line, col)
                    } else {
                        0
                    },
                    clip(&d.src()[e.start..e.end], 200),
                    clip(e.insert.as_bytes(), 200),
                )
            })
            .collect();
        let protected = tree_edit::touches_comments(d, &p);
        let valid = if d.is_valid()
            && matches!(operation, Operation::Replace { .. })
            && !p.edits.is_empty()
        {
            Document::parse_as(undo::apply(d.src(), &p.edits)?.0, d.dialect).is_valid()
        } else {
            d.is_valid()
        };
        Ok(Sample {
            count: p.edits.len(),
            rows,
            valid,
            protected,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(s: &str, op: Operation) -> String {
        let d = Document::parse(s);
        let p = plan(&d, &op).unwrap();
        let (bytes, undo) = undo::apply(d.src(), &p.edits).unwrap();
        assert_eq!(undo::apply(&bytes, &undo).unwrap().0, d.src());
        String::from_utf8(bytes).unwrap()
    }
    #[test]
    fn stable_sort_and_remove() {
        assert_eq!(
            run(
                r#"{"b":2.370, "a":1, "a":0}"#,
                Operation::SortKeys {
                    node: 0,
                    desc: false
                }
            ),
            r#"{"a":1, "a":0, "b":2.370}"#
        );
        assert_eq!(
            run(
                "[9007199254740993,9007199254740992]",
                Operation::SortArray {
                    node: 0,
                    field: String::new(),
                    desc: false
                }
            ),
            "[9007199254740992,9007199254740993]"
        );
        assert_eq!(
            run("[null,1,null,2,null]", Operation::StripNull { node: 0 }),
            "[1,2]"
        );
        assert_eq!(run("[1,1.0,1,1]", Operation::Unique { node: 0 }), "[1,1.0]");
    }
    #[test]
    fn replacements_respect_tokens_and_selection() {
        let src = r#"{"a":"a","b":"a"}"#;
        let op = |scope: &str, selection| Operation::Replace {
            query: "(a)".into(),
            replacement: "${1}X".into(),
            regex: true,
            sensitive: true,
            scope: scope.into(),
            selection,
            single: None,
        };
        assert_eq!(run(src, op("keys", None)), r#"{"aX":"a","b":"a"}"#);
        assert_eq!(
            run(src, op("values", Some([5, 8]))),
            r#"{"a":"aX","b":"a"}"#
        );
    }
}
