//! A flat projection of the expanded branches. Only the visible slice crosses IPC.
use super::*;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default, Deserialize, PartialEq)]
pub struct View {
    expanded: Vec<String>,
    filter: String,
}

struct Position {
    id: NodeId,
    index: u32,
    depth: u32,
    key: u64,
    expanded: bool,
    matched: bool,
}

#[derive(Default)]
pub struct Projection {
    view: View,
    positions: Vec<Position>,
    matches: usize,
}

#[derive(Serialize)]
pub struct Item {
    row: Row,
    depth: u32,
    key: String,
    expanded: bool,
    matched: bool,
}

#[derive(Serialize)]
pub struct Page {
    rows: Vec<Item>,
    total: usize,
    matches: usize,
    target: Option<usize>,
    expanded: Vec<String>,
}

fn matches(doc: &Document, id: NodeId, needle: &str) -> bool {
    let contains = |token: &[u8]| {
        jsoncore::string_value(token)
            .to_lowercase()
            .contains(needle)
    };
    doc.key(id).is_some_and(contains)
        || (!matches!(doc.node(id).kind, Kind::Array | Kind::Object) && contains(doc.text(id)))
}

impl Projection {
    fn build(doc: &Document, mut view: View, reveal: Option<NodeId>) -> Self {
        let needle = view.filter.to_lowercase();
        let mut flags = vec![];
        let mut count = 0;
        if !needle.is_empty() {
            // 1 = ancestor, 2 = direct match. One reverse pass also handles deep trees.
            flags.resize(doc.nodes.len(), 0u8);
            for (i, n) in doc.nodes.iter().enumerate().rev() {
                if matches(doc, i as NodeId, &needle) {
                    flags[i] |= 2;
                    count += 1;
                }
                if flags[i] != 0 && n.parent != NONE {
                    flags[n.parent as usize] |= 1;
                }
            }
        }
        let mut expanded: HashSet<u64> = view
            .expanded
            .iter()
            .filter_map(|s| s.parse().ok())
            .collect();
        let depth = view
            .expanded
            .iter()
            .find_map(|s| s.strip_prefix('@')?.parse::<usize>().ok())
            .unwrap_or(0);
        let mut closed: HashSet<u64> = view
            .expanded
            .iter()
            .filter_map(|s| s.strip_prefix('!')?.parse().ok())
            .collect();
        let mut positions = Vec::new();
        // Stack holds the end of each ancestor's subtree, its path hash and next child index.
        let mut stack: Vec<(NodeId, u64, u32)> = Vec::new();
        let mut id = 0;
        while (id as usize) < doc.nodes.len() {
            while stack.last().is_some_and(|s| s.0 <= id) {
                stack.pop();
            }
            let n = doc.node(id);
            let mut index = 0;
            let mut key = 0;
            if let Some((_, parent, next)) = stack.last_mut() {
                index = *next;
                *next += 1;
                if matches!(n.kind, Kind::Array | Kind::Object) {
                    // Stable across edits higher in the document, without concatenating paths.
                    let mut h = DefaultHasher::new();
                    parent.hash(&mut h);
                    if let Some(k) = doc.key(id) {
                        k.hash(&mut h)
                    } else {
                        index.hash(&mut h)
                    }
                    key = h.finish();
                }
            }
            if !flags.is_empty() && flags[id as usize] == 0 {
                id = n.next;
                continue;
            }
            if reveal.is_some_and(|target| id < target && target < n.next) {
                if closed.remove(&key) {
                    view.expanded.retain(|v| v != &format!("!{key}"));
                }
                if stack.len() >= depth && expanded.insert(key) {
                    view.expanded.push(key.to_string());
                }
            }
            let open = n.next > id + 1
                && if flags.is_empty() {
                    !closed.contains(&key) && (stack.len() < depth || expanded.contains(&key))
                } else {
                    flags[id as usize] & 1 != 0
                };
            positions.push(Position {
                id,
                index,
                depth: stack.len() as u32,
                key,
                expanded: open,
                matched: !flags.is_empty() && flags[id as usize] & 2 != 0,
            });
            if open {
                stack.push((n.next, key, 0));
                id += 1;
            } else {
                id = n.next;
            }
        }
        Self {
            view,
            positions,
            matches: count,
        }
    }
}

#[tauri::command]
pub async fn tree_page(
    doc: DocId,
    view: View,
    first: usize,
    limit: usize,
    reveal: Option<NodeId>,
    state: State<'_, AppState>,
) -> Result<Page, String> {
    let open = state.get(doc)?;
    if let Some(id) = reveal {
        open.check_node(id)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = open.tree.lock().map_err(poisoned)?;
        if cache.view != view || reveal.is_some() || cache.positions.is_empty() {
            *cache = Projection::build(&open.doc, view, reveal);
        }
        let target = reveal.and_then(|id| cache.positions.binary_search_by_key(&id, |p| p.id).ok());
        let rows = cache
            .positions
            .iter()
            .skip(first)
            .take(limit.min(MAX_ROWS_PER_CALL))
            .map(|p| {
                let index = (open.doc.node(p.id).parent != NONE).then_some(p.index as usize);
                Item {
                    row: make_row(&open, p.id, index),
                    key: p.key.to_string(),
                    depth: p.depth,
                    expanded: p.expanded,
                    matched: p.matched,
                }
            })
            .collect();
        Ok(Page {
            rows,
            target,
            total: cache.positions.len(),
            matches: cache.matches,
            expanded: cache.view.expanded.clone(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matching_container_keeps_matching_descendants_visible() {
        let doc = Document::parse(r#"{"name":{"name":1}}"#);
        let view = View { filter: "name".into(), ..View::default() };
        let page = Projection::build(&doc, view, None);
        assert_eq!(page.matches, 2);
        assert_eq!(page.positions.len(), 3);
        assert!(page.positions[1].expanded);
    }

    #[test]
    fn reveal_and_filter_keep_original_indices() {
        let s = format!(
            r#"{{"items":[{}{{"city":"Łódź","skip":1}}]}}"#,
            "null,".repeat(5000)
        );
        let doc = Document::parse(s.into_bytes());
        let hit = 5003;
        let p = Projection::build(&doc, View::default(), Some(hit));
        assert_eq!(p.positions[5003].id, hit);
        assert_eq!(p.view.expanded.len(), 3);
        let f = Projection::build(
            &doc,
            View {
                filter: "łÓDŹ".into(),
                ..View::default()
            },
            None,
        );
        assert_eq!(f.matches, 1);
        assert_eq!(f.positions.len(), 4);
        assert_eq!(f.positions[2].index, 5000);
        assert!(f.positions[3].matched);
        let f = Projection::build(
            &doc,
            View {
                filter: "items".into(),
                ..View::default()
            },
            None,
        );
        assert_eq!(f.positions.len(), 2);
    }
}

// Only inspect the start of visible objects. Never decode a huge string to
// render one short label, and never convert numeric ids to floating point.
pub fn summary(doc: &Document, id: NodeId) -> String {
    let mut name = None;
    let mut identifier = None;
    for c in doc.children(id).take(32) {
        let Some(key) = doc.key(c).filter(|k| k.len() <= 32) else {
            continue;
        };
        let field = match jsoncore::string_value(key).as_ref() {
            "id" if identifier.is_none() => &mut identifier,
            "name" if name.is_none() => &mut name,
            _ => continue,
        };
        let raw = doc.text(c);
        if raw.len() > 1024 || !matches!(doc.node(c).kind, Kind::String | Kind::Number) {
            continue;
        }
        let value = jsoncore::string_value(raw);
        if !value.trim().is_empty() {
            *field = Some(clip(value.as_bytes(), 72).replace(['\n', '\r', '\t'], " "));
        }
        if name.is_some() && identifier.is_some() {
            break;
        }
    }
    match (identifier, name) {
        (Some(id), Some(label)) => format!("#{id} · {label}"),
        (Some(id), None) => format!("#{id}"),
        (None, Some(label)) => label,
        _ => String::new(),
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    objects: usize,
    arrays: usize,
    strings: usize,
    numbers: usize,
    booleans: usize,
    nulls: usize,
    keys: usize,
    depth: usize,
    longest_array: usize,
    widest_object: usize,
    fields: Vec<(String, usize, usize, usize)>,
    largest: Vec<(NodeId, usize)>,
}

fn statistics(doc: &Document) -> Stats {
    let mut out = Stats::default();
    let mut ends = Vec::new();
    let mut fields: HashMap<std::borrow::Cow<'_, str>, (usize, usize, usize)> = HashMap::new();
    let mut largest = std::collections::BinaryHeap::new();
    for (i, node) in doc.nodes.iter().enumerate() {
        let id = i as NodeId;
        while ends.last().is_some_and(|&end| end <= id) {
            ends.pop();
        }
        out.keys += usize::from(node.key_start != NONE);
        let bytes = (node.end - node.start) as usize;
        if let Some(key) = doc.key(id) {
            let item = fields.entry(jsoncore::string_value(key)).or_default();
            item.0 += 1;
            item.1 += bytes;
            item.2 |= 1 << (node.kind as usize);
        }
        if id != 0 && matches!(node.kind, Kind::Object | Kind::Array) {
            largest.push(std::cmp::Reverse((bytes, id)));
            if largest.len() > 10 {
                largest.pop();
            }
        }
        match node.kind {
            Kind::Object => {
                out.objects += 1;
                out.widest_object = out.widest_object.max(doc.children(id).count());
            }
            Kind::Array => {
                out.arrays += 1;
                out.longest_array = out.longest_array.max(doc.children(id).count());
            }
            Kind::Number => out.numbers += 1,
            Kind::String => out.strings += 1,
            Kind::Null => out.nulls += 1,
            Kind::True | Kind::False => out.booleans += 1,
            Kind::Invalid => {}
        }
        if matches!(node.kind, Kind::Object | Kind::Array) {
            ends.push(node.next);
            out.depth = out.depth.max(ends.len());
        }
    }
    let mut ranked: Vec<_> = fields.into_iter().collect();
    ranked.sort_unstable_by(|a, b| b.1 .0.cmp(&a.1 .0).then_with(|| a.0.cmp(&b.0)));
    out.fields = ranked
        .into_iter()
        .take(100)
        .map(|(key, (count, bytes, kinds))| (clip(key.as_bytes(), 256), count, bytes, kinds))
        .collect();
    out.largest = largest
        .into_sorted_vec()
        .into_iter()
        .map(|std::cmp::Reverse((size, id))| (id, size))
        .collect();
    out
}

#[tauri::command]
pub async fn tree_stats(
    doc: DocId,
    revision: u32,
    state: State<'_, AppState>,
) -> Result<Stats, String> {
    let open = state.get(doc)?;
    if open.revision != revision {
        return Err("treeBusy".into());
    }
    tauri::async_runtime::spawn_blocking(move || statistics(&open.doc))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod info_tests {
    use super::*;
    #[test]
    fn labels_and_structure_count_direct_children() {
        let d = Document::parse(
            r#"[{"name":"Zo\u00eb","id":9007199254740993,"other":[false,null]},{}]"#,
        );
        assert_eq!(summary(&d, 1), "#9007199254740993 · Zoë");
        let s = statistics(&d);
        assert_eq!(
            (s.depth, s.keys, s.longest_array, s.widest_object),
            (3, 3, 2, 3)
        );
        assert_eq!(
            (s.objects, s.arrays, s.strings, s.numbers, s.booleans, s.nulls),
            (2, 2, 1, 1, 1, 1)
        );
    }
    #[test]
    fn deeply_nested_stats_are_iterative() {
        let d = Document::parse(format!("{}{}", "[".repeat(100000), "]".repeat(100000)));
        assert_eq!(statistics(&d).depth, 100000);
    }
}
