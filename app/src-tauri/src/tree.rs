//! A flat projection of the expanded branches. Only the visible slice crosses IPC.
use super::*;
mod levels;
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
}

#[derive(Default)]
pub struct Projection {
    view: View,
    positions: Vec<Position>,
    levels: Option<levels::Levels>,
    // One bit per visible row only while filtering.
    hits: Vec<u64>,
    ready: bool,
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
        let value = jsoncore::string_value(token);
        // Keep Unicode case conversion (including contextual mappings) for
        // non-ASCII values. Most keys, numbers and booleans need no allocation.
        if value.is_ascii() {
            if needle.len() > value.len() || !needle.is_ascii() {
                return false;
            }
            if value.len() <= 128 {
                return value
                    .as_bytes()
                    .windows(needle.len())
                    .any(|part| part.eq_ignore_ascii_case(needle.as_bytes()));
            }
            // Bound temporary memory for a single multi-megabyte string.
            let step = 4096.max(needle.len());
            return (0..value.len()).step_by(step).any(|start| {
                let end = (start + step + needle.len() - 1).min(value.len());
                value[start..end].to_ascii_lowercase().contains(needle)
            });
        }
        value.to_lowercase().contains(needle)
    };
    doc.key(id).is_some_and(contains)
        || (!matches!(doc.node(id).kind, Kind::Array | Kind::Object) && contains(doc.text(id)))
}

// Expansion keys are persisted in sessions, including the root key 0.
fn branch_key(doc: &Document, id: NodeId, parent: u64, index: u32) -> u64 {
    let node = doc.node(id);
    if node.parent == NONE || !matches!(node.kind, Kind::Array | Kind::Object) {
        return 0;
    }
    let mut h = DefaultHasher::new();
    parent.hash(&mut h);
    if let Some(key) = doc.key(id) {
        key.hash(&mut h);
    } else {
        index.hash(&mut h);
    }
    h.finish()
}

impl Projection {
    fn total(&self) -> usize {
        self.levels
            .as_ref()
            .map_or(self.positions.len(), |index| index.total)
    }

    fn locate(&self, doc: &Document, id: NodeId) -> Option<usize> {
        if let Some(levels) = &self.levels {
            return levels.locate(doc, id);
        }
        self.positions.binary_search_by_key(&id, |p| p.id).ok()
    }

    fn expanded(&self, doc: &Document, row: usize) -> bool {
        self.positions
            .get(row + 1)
            .is_some_and(|next| doc.node(next.id).parent == self.positions[row].id)
    }

    fn matched(&self, row: usize) -> bool {
        self.hits
            .get(row / 64)
            .is_some_and(|bits| bits & (1 << (row % 64)) != 0)
    }

    // Reconstruct ancestors just once at the viewport boundary. Every visible
    // ancestor is in the projection, so no scan of a million siblings is needed.
    fn rows(&self, open: &Open, first: usize, limit: usize) -> Vec<Item> {
        if let Some(levels) = &self.levels {
            return levels.rows(open, first, limit);
        }
        let doc = &open.doc;
        let Some(start) = self.positions.get(first) else {
            return vec![];
        };
        let mut stack: Vec<(NodeId, u64)> = Vec::new();
        let mut parent = doc.node(start.id).parent;
        while parent != NONE {
            let Some(at) = self.locate(doc, parent) else {
                return vec![];
            };
            stack.push((parent, self.positions[at].index as u64));
            parent = doc.node(parent).parent;
        }
        stack.reverse();
        let mut key = 0;
        for (id, index) in &mut stack {
            key = branch_key(doc, *id, key, *index as u32);
            *index = key;
        }
        self.positions
            .iter()
            .enumerate()
            .skip(first)
            .take(limit.min(MAX_ROWS_PER_CALL))
            .map(|(i, p)| {
                let parent = doc.node(p.id).parent;
                while stack.last().is_some_and(|v| v.0 != parent) {
                    stack.pop();
                }
                let key = branch_key(doc, p.id, stack.last().map_or(0, |v| v.1), p.index);
                let depth = stack.len() as u32;
                let expanded = self.expanded(doc, i);
                if expanded {
                    stack.push((p.id, key));
                }
                Item {
                    row: make_row(open, p.id, (parent != NONE).then_some(p.index as usize)),
                    depth,
                    key: key.to_string(),
                    expanded,
                    matched: self.matched(i),
                }
            })
            .collect()
    }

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
        if flags.is_empty() && closed.is_empty() && expanded.is_empty() && reveal.is_none() {
            if let Some(levels) = levels::Levels::build(doc, depth) {
                return Self {
                    levels: Some(levels),
                    view,
                    ready: true,
                    ..Self::default()
                };
            }
        }
        let mut positions = Vec::new();
        let mut hits = Vec::new();
        // A depth preset or filter does not need millions of path hashes.
        let need_keys =
            flags.is_empty() && (reveal.is_some() || !expanded.is_empty() || !closed.is_empty());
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
                if need_keys {
                    key = branch_key(doc, id, *parent, index);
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
            if !flags.is_empty() && flags[id as usize] & 2 != 0 {
                let row = positions.len();
                hits.resize(row / 64 + 1, 0u64);
                hits[row / 64] |= 1 << (row % 64);
            }
            positions.push(Position { id, index });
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
            levels: None,
            hits,
            ready: true,
            matches: count,
        }
    }
}

#[tauri::command]
pub async fn tree_page(
    doc: DocId,
    revision: u32,
    view: View,
    first: usize,
    limit: usize,
    reveal: Option<NodeId>,
    state: State<'_, AppState>,
) -> Result<Page, String> {
    let open = state.get(doc)?;
    if open.revision != revision {
        return Err("treeBusy".into());
    }
    if let Some(id) = reveal {
        open.check_node(id)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = open.tree.lock().map_err(poisoned)?;
        if !cache.ready
            || cache.view != view
            || reveal.is_some_and(|id| cache.locate(&open.doc, id).is_none())
        {
            // Release the old allocation before constructing the replacement.
            *cache = Projection::default();
            *cache = Projection::build(&open.doc, view, reveal);
        }
        let target = reveal.and_then(|id| cache.locate(&open.doc, id));
        let rows = cache.rows(&open, first, limit);
        Ok(Page {
            rows,
            target,
            total: cache.total(),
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
    fn page_boundaries_reconstruct_path_keys_and_depth() {
        let open = Open::new(
            br#"{"a":[{"b":1,"c":[2,3]},{"b":4}],"d":[[5],6]}"#.to_vec(),
            false,
        );
        let all = Projection::build(
            &open.doc,
            View {
                expanded: vec!["@12".into()],
                filter: String::new(),
            },
            None,
        );
        let rows = all.rows(&open, 0, 100);
        assert_eq!(rows.len(), open.doc.nodes.len());
        for (i, item) in rows.iter().enumerate() {
            let one = all.rows(&open, i, 1).pop().unwrap();
            assert_eq!(one.key, item.key);
            assert_eq!(one.depth as usize, open.doc.path(item.row.id).len() - 1);
            assert_eq!(
                one.expanded,
                open.doc.children(item.row.id).next().is_some()
            );
        }
        let closed = Projection::build(
            &open.doc,
            View {
                expanded: vec!["@12".into(), format!("!{}", rows[2].key)],
                filter: String::new(),
            },
            None,
        );
        assert!(closed.locate(&open.doc, 3).is_none());
        let next = closed.rows(&open, 3, 1).pop().unwrap();
        assert_eq!(next.row.label.as_deref(), Some("1"));
        assert_eq!(next.key, rows[next.row.id as usize].key);
        assert!(closed.rows(&open, usize::MAX, 10).is_empty());
        assert_eq!(std::mem::size_of::<Position>(), 8);
    }

    #[test]
    fn filtered_pages_keep_original_indices_and_cross_bitset_boundaries() {
        let src = format!(r#"[{}null]"#, r#"null,{"k":"FoO"},"#.repeat(155));
        let open = Open::new(src.into_bytes(), false);
        let page = Projection::build(
            &open.doc,
            View {
                filter: "foo".into(),
                ..View::default()
            },
            None,
        );
        assert_eq!(page.matches, 155);
        for i in [1, 63, 64, 127, 128, 255, 309] {
            let item = page.rows(&open, i, 1).pop().unwrap();
            assert_eq!(item.matched, i % 2 == 0);
            if !item.matched {
                assert_eq!(item.row.label.unwrap(), i.to_string());
                assert!(item.expanded);
            }
        }
        let text = format!("\"{}ABcD{}\"", "x".repeat(4094), "y".repeat(9000));
        assert!(matches(&Document::parse(text), 0, "abcd"));
    }

    #[test]
    fn repeated_page_reads_cache_large_counts_per_revision() {
        let open = Open::new(format!("[{}0]", "1,".repeat(50000)).into_bytes(), false);
        assert_eq!(open.child_count(0), 50001);
        assert_eq!(open.child_count(0), 50001);
        assert_eq!(open.wide_counts.lock().unwrap().len(), 1);
        let replacement = Open::new(b"[]".to_vec(), false);
        assert_eq!(replacement.child_count(0), 0);
    }

    #[test]
    fn matching_container_keeps_matching_descendants_visible() {
        let doc = Document::parse(r#"{"name":{"name":1}}"#);
        let view = View {
            filter: "name".into(),
            ..View::default()
        };
        let page = Projection::build(&doc, view, None);
        assert_eq!(page.matches, 2);
        assert_eq!(page.positions.len(), 3);
        assert!(page.expanded(&doc, 1));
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
        assert!(f.matched(3));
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

// Opt in with scripts/bench-tree.sh. Measure the native operations separately
// from file IO, IPC, WebKit layout and the user's interaction time.
#[cfg(test)]
mod bench {
    use super::*;
    use std::hint::black_box;

    #[test]
    #[ignore = "requires a jsongen fixture"]
    fn native_tree() {
        let path = std::env::var("JSON_EDITOR_BENCH_FILE").unwrap();
        let data = std::fs::read(path).unwrap();
        let start = Instant::now();
        let mut open = Open::new(data, false);
        open.tree_editable = true;
        let meta = Meta::default();
        black_box(doc_info(1, &open, &meta, 0.0));
        println!(
            "native bytes={} nodes={} index_ms={:.1}",
            open.doc.src().len(),
            open.doc.nodes.len(),
            start.elapsed().as_secs_f64() * 1000.
        );
        for (level, filter) in [
            ("@1", ""),
            ("@2", ""),
            ("@12", ""),
            ("@1", "absent_013"),
            ("@1", "łÓdź"),
        ] {
            let start = Instant::now();
            let projection = Projection::build(
                &open.doc,
                View {
                    expanded: vec![level.into()],
                    filter: filter.into(),
                },
                None,
            );
            println!(
                "tree {level} filter={filter:?} rows={} hits={} build_ms={:.1} capacity_bytes={}",
                projection.total(),
                projection.matches,
                start.elapsed().as_secs_f64() * 1000.,
                projection.positions.capacity() * std::mem::size_of::<Position>()
                    + projection
                        .levels
                        .as_ref()
                        .map_or(0, |index| index.capacity_bytes())
                    + projection.hits.capacity() * std::mem::size_of::<u64>()
            );
            black_box(projection);
        }
        let start = Instant::now();
        let changed = undo::change(
            &open,
            Some(tree_edit::TreeOp::SetValue {
                node: 4,
                text: "123".into(),
            }),
            None,
        )
        .unwrap();
        println!("edit_ms={:.1}", start.elapsed().as_secs_f64() * 1000.);
        assert_eq!(changed.doc.text(4), b"123");
    }
}
