use super::*;
use std::sync::Mutex;

#[derive(Default)]
pub struct Finder(pub Mutex<Vec<String>>);

#[tauri::command]
pub fn take_files(state: State<'_, Finder>) -> Vec<String> {
    std::mem::take(&mut *state.0.lock().unwrap())
}

pub fn pointer(doc: &Document, path: &str) -> Option<NodeId> {
    let mut id = doc.root()?;
    if path.is_empty() {
        return Some(id);
    }
    for token in path.strip_prefix('/')?.split('/') {
        let key = token.replace("~1", "/").replace("~0", "~");
        let mut children = doc.children(id);
        id = match doc.node(id).kind {
            Kind::Array if key == "0" || (!key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit())) => {
                children.nth(key.parse().ok()?)?
            }
            Kind::Object => {
                children.find(|&i| doc.key(i).is_some_and(|k| jsoncore::string_value(k) == key))?
            }
            _ => return None,
        };
    }
    Some(id)
}

pub fn path_query(doc: &Document, q: &str) -> Result<Vec<NodeId>, String> {
    if q.starts_with('/') {
        return Ok(pointer(doc, q).into_iter().collect());
    }
    let path = if let Some(rest) = q
        .strip_prefix("data")
        .filter(|s| s.starts_with(['.', '[']) || s.is_empty())
    {
        "$".to_owned() + rest
    } else if q == "." {
        "$".into()
    } else if q.starts_with(".[") {
        "$".to_owned() + &q[1..]
    } else if q.starts_with('.') {
        "$".to_owned() + q
    } else {
        q.to_owned()
    };
    jsoncore::json_path_checked(doc, &path, MAX_QUERY_NODES)
}

// Save the matched prefix length at each depth. No concatenated path strings
// per node, even in a deeply nested or very wide document.
pub fn fuzzy(open: &Open, q: &str) -> SearchResult {
    let chars: Vec<_> = q
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '.' | '/' | '›' | '[' | ']'))
        .flat_map(char::to_lowercase)
        .collect();
    let mut result = SearchResult {
        mode: "text",
        hits: vec![],
        total: 0,
        error: None,
    };
    if chars.is_empty() {
        return result;
    }
    let mut stack: Vec<(u32, usize, usize)> = vec![];
    for (i, n) in open.doc.nodes.iter().enumerate() {
        let id = i as u32;
        while stack.last().is_some_and(|s| s.0 <= id) {
            stack.pop();
        }
        let mut matched = 0;
        if let Some((_, prefix, index)) = stack.last_mut() {
            matched = *prefix;
            let name = open
                .doc
                .key(id)
                .map(jsoncore::string_value)
                .unwrap_or_else(|| index.to_string().into());
            *index += 1;
            for c in name.chars().flat_map(char::to_lowercase) {
                if c == chars[matched] {
                    matched += 1;
                }
                if matched == chars.len() {
                    result.total += 1;
                    if result.hits.len() < MAX_SEARCH_HITS {
                        result
                            .hits
                            .push(make_hit(open, id, true, member_anchor(open, id)));
                    }
                    matched = *prefix;
                    break;
                }
            }
        }
        if n.next > id + 1 {
            stack.push((n.next, matched, 0));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copied_paths_and_fuzzy_navigation() {
        let open = Open::new(br#"{"users":[{"first/name~":"A"}]}"#.to_vec(), true);
        for path in [
            "/users/0/first~1name~0",
            r#"data.users[0]["first/name~"]"#,
            r#".users[0]["first/name~"]"#,
            "$.users[0]['first/name~']",
        ] {
            assert_eq!(path_query(&open.doc, path).unwrap(), [3]);
        }
        assert!(pointer(&open.doc, "/users/1").is_none());
        assert_eq!(fuzzy(&open, "usr frnm").hits[0].id, 3);
    }

    #[test]
    fn pointer_requires_unsigned_canonical_array_indices() {
        let d = Document::parse("[0,1]");
        assert_eq!(pointer(&d, "/1"), Some(2));
        for p in ["/+1", "/01", "/-0", "/"] {
            assert!(pointer(&d, p).is_none());
        }
        assert_eq!(pointer(&Document::parse(r#"{"+1":1}"#), "/+1"), Some(1));
    }

    #[test]
    fn wildcard_keeps_late_matches_and_rejects_partial_exports() {
        let d = Document::parse(format!("[{}{{\"marker\":5}}]", "0,".repeat(1_000_000)));
        assert_eq!(path_query(&d, "$[*].marker").unwrap(), [1_000_002]);
        assert_eq!(path_query(&d, "$[*]").unwrap_err(), "queryLimit");
        assert_eq!(path_query(&d, "$[:1000000]").unwrap().len(), 1_000_000);
        assert_eq!(path_query(&d, "$[:].marker").unwrap_err(), "queryLimit");
    }
}
