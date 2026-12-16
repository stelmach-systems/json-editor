//! Structural edits from the tree, expressed as a single transaction of disjoint replacements.
//! The editor applies it like any typed change, so undo works and nothing
//! outside the edited member is rewritten.

use jsoncore::{Dialect, Document, Kind, NodeId, NONE};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum TreeOp {
    Transfer {
        source: super::DocId,
        revision: u32,
        line: bool,
        from: Option<usize>,
        to: usize,
        replace: bool,
        before: Option<NodeId>,
    },
    #[serde(skip)]
    Prepared(Plan),
    Repair,
    Layout {
        minify: bool,
        indent: Option<String>,
    },
    Merge {
        node: NodeId,
        value: String,
        before: Option<NodeId>,
        key: Option<String>,
        replace: bool,
    },
    Bulk {
        operation: crate::bulk::Operation,
    },
    /// Replace a value. Text that is not valid JSON is stored as a string.
    SetValue {
        node: NodeId,
        text: String,
    },
    RenameKey {
        node: NodeId,
        name: String,
    },
    Duplicate {
        node: NodeId,
    },
    Add {
        node: NodeId,
        key: Option<String>,
        value: String,
    },
    Remove {
        nodes: Vec<NodeId>,
    },
    Move {
        nodes: Vec<NodeId>,
        target: Option<NodeId>,
        placement: Placement,
    },
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Placement {
    Before,
    After,
    Inside,
    Up,
    Down,
}

/// Byte range to replace and the replacement.
#[derive(Debug, PartialEq, Clone)]
pub struct ByteEdit {
    pub start: usize,
    pub end: usize,
    pub insert: String,
}

/// The same edit in UTF-16 units, as the editing component counts.
#[derive(Serialize)]
pub struct TextEdit {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

fn member_start(doc: &Document, id: NodeId) -> usize {
    let n = doc.node(id);
    (if n.key_start == NONE {
        n.start
    } else {
        n.key_start
    }) as usize
}

fn siblings(doc: &Document, id: NodeId) -> (Option<NodeId>, Option<NodeId>) {
    let parent = doc.node(id).parent;
    if parent == NONE {
        return (None, None);
    }
    let mut prev = None;
    for child in doc.children(parent) {
        if child == id {
            break;
        }
        prev = Some(child);
    }
    let next = doc.node(id).next;
    (prev, (next < doc.node(parent).next).then_some(next))
}

fn text(doc: &Document, start: usize, end: usize) -> String {
    String::from_utf8_lossy(&doc.src()[start..end]).into_owned()
}

fn valid_value(doc: &Document, value: &str) -> bool {
    let dialect = if doc.dialect == Dialect::Jsonl {
        if value.contains('\n') {
            return false;
        }
        Dialect::Json
    } else {
        doc.dialect
    };
    let parsed = Document::parse_as(value.as_bytes(), dialect);
    parsed.is_valid() && !parsed.nodes.is_empty() && parsed.text(0) == value.as_bytes()
}

fn single(doc: &Document, op: &TreeOp) -> Result<ByteEdit, String> {
    let id = match op {
        TreeOp::SetValue { node, .. }
        | TreeOp::RenameKey { node, .. }
        | TreeOp::Duplicate { node } => *node,
        _ => return Err("invalidOperation".into()),
    };
    if id as usize >= doc.nodes.len() {
        return Err("unknown node".to_string());
    }
    let node = *doc.node(id);
    let (start, end) = (node.start as usize, node.end as usize);
    match op {
        TreeOp::SetValue { text: new, .. } => {
            if id == 0 && doc.dialect == Dialect::Jsonl {
                return Err("invalidTarget".into());
            }
            let trimmed = new.trim();
            let insert = if valid_value(doc, trimmed) {
                trimmed.to_string()
            } else {
                serde_json::to_string(new).map_err(|e| e.to_string())?
            };
            Ok(ByteEdit { start, end, insert })
        }
        TreeOp::RenameKey { name, .. } => {
            let key = doc.key(id).ok_or("this element has no key")?;
            let key_start = node.key_start as usize;
            let insert = serde_json::to_string(name).map_err(|e| e.to_string())?;
            Ok(ByteEdit {
                start: key_start,
                end: key_start + key.len(),
                insert,
            })
        }
        TreeOp::Duplicate { .. } => {
            if node.parent == NONE {
                return Err("the root element cannot be duplicated".to_string());
            }
            let from = member_start(doc, id);
            // Reuse the separator already in front of this member so the copy
            // lands on its own line with the same indentation.
            let separator = if doc.dialect == Dialect::Jsonl || !doc.comments.is_empty() {
                layout(doc, node.parent).0
            } else {
                match siblings(doc, id) {
                    (Some(prev), _) => text(doc, doc.node(prev).end as usize, from),
                    (None, Some(next)) => text(doc, end, member_start(doc, next)),
                    (None, None) => format!(
                        ",{}",
                        text(doc, doc.node(node.parent).start as usize + 1, from)
                    ),
                }
            };
            Ok(ByteEdit {
                start: end,
                end,
                insert: format!("{separator}{}", text(doc, from, end)),
            })
        }
        _ => Err("invalidOperation".into()),
    }
}

pub struct Plan {
    pub edits: Vec<ByteEdit>,
    pub focus: Option<NodeId>,
}

#[derive(Serialize)]
pub struct Transaction {
    edits: Vec<TextEdit>,
    focus: Option<NodeId>,
}

impl Plan {
    pub fn into_editor(self, doc: &Document) -> Transaction {
        let mut cursor = 0;
        let mut units = 0;
        let edits = self
            .edits
            .into_iter()
            .map(|edit| {
                let from = units + utf16_len(&doc.src()[cursor..edit.start]);
                let to = from + utf16_len(&doc.src()[edit.start..edit.end]);
                units = to;
                cursor = edit.end;
                TextEdit {
                    from,
                    to,
                    insert: edit.insert,
                }
            })
            .collect();
        Transaction {
            edits,
            focus: self.focus,
        }
    }
}

fn container(doc: &Document, id: NodeId) -> Result<Kind, String> {
    match doc.nodes.get(id as usize).map(|n| n.kind) {
        Some(k @ (Kind::Array | Kind::Object)) => Ok(k),
        _ => Err("invalidTarget".into()),
    }
}

fn layout(doc: &Document, parent: NodeId) -> (String, String) {
    if parent == 0 && doc.dialect == Dialect::Jsonl {
        let crlf = doc
            .src()
            .split_inclusive(|&c| c == b'\n')
            .next()
            .is_some_and(|s| s.ends_with(b"\r\n"));
        return ((if crlf { "\r\n" } else { "\n" }).into(), ":".into());
    }
    // A separator may contain someone else's comment. Never copy it.
    if !doc.comments.is_empty() {
        return (", ".into(), ": ".into());
    }
    let n = doc.node(parent);
    let mut children = doc.children(parent);
    let Some(first) = children.next() else {
        let space = text(doc, n.start as usize + 1, n.end as usize - 1);
        let sep = if space.contains('\n') {
            format!(",{}{}", space, jsoncore::detect_indent(doc.src()))
        } else {
            format!(",{space}")
        };
        return (sep, if space.is_empty() { ":" } else { ": " }.into());
    };
    let separator = if let Some(second) = children.next() {
        text(doc, doc.node(first).end as usize, member_start(doc, second))
    } else {
        format!(
            ",{}",
            text(doc, n.start as usize + 1, member_start(doc, first))
        )
    };
    let colon = doc
        .key(first)
        .map(|key| {
            text(
                doc,
                member_start(doc, first) + key.len(),
                doc.node(first).start as usize,
            )
        })
        .unwrap_or_else(|| ":".into());
    (separator, colon)
}

fn append(doc: &Document, parent: NodeId, member: String, sep: &str) -> ByteEdit {
    let n = doc.node(parent);
    if let Some(last) = doc.children(parent).last() {
        let end = doc.node(last).end as usize;
        return ByteEdit {
            start: end,
            end,
            insert: format!("{sep}{member}"),
        };
    }
    if parent == 0 && doc.dialect == Dialect::Jsonl {
        return ByteEdit {
            start: 0,
            end: 0,
            insert: member,
        };
    }
    let at = n.start as usize + 1;
    ByteEdit {
        start: at,
        end: at,
        insert: format!("{}{member}", &sep[1..]),
    }
}

fn add(doc: &Document, node: NodeId, key: &Option<String>, value: &str) -> Result<Plan, String> {
    let kind = container(doc, node)?;
    let value = value.trim_matches([' ', '\t', '\n', '\r']);
    if !valid_value(doc, value) {
        return Err("invalidValue".into());
    }
    let (sep, colon) = layout(doc, node);
    let member = match (kind, key) {
        (Kind::Object, Some(key)) => {
            if doc.children(node).any(|c| {
                doc.key(c)
                    .is_some_and(|k| jsoncore::string_value(k) == key.as_str())
            }) {
                return Err("keyExists".into());
            }
            format!(
                "{}{colon}{value}",
                serde_json::to_string(key).map_err(|e| e.to_string())?
            )
        }
        (Kind::Array, None) => value.to_owned(),
        _ => return Err("invalidTarget".into()),
    };
    Ok(Plan {
        edits: vec![append(doc, node, member, &sep)],
        focus: Some(doc.node(node).next),
    })
}

fn group(doc: &Document, ids: &[NodeId]) -> Result<(NodeId, Vec<NodeId>), String> {
    let mut nodes = ids.to_vec();
    nodes.sort_unstable();
    nodes.dedup();
    let first = *nodes.first().ok_or("invalidTarget")?;
    let parent = doc.nodes.get(first as usize).ok_or("invalidTarget")?.parent;
    if parent == NONE
        || nodes.iter().any(|&id| {
            doc.nodes
                .get(id as usize)
                .is_none_or(|n| n.parent != parent)
        })
    {
        return Err("siblingsOnly".into());
    }
    Ok((parent, nodes))
}

// Delete each consecutive run in a single splice. The final run consumes the
// preceding comma. All other runs consume the comma after their last member.
pub(super) fn removals(doc: &Document, parent: NodeId, nodes: &[NodeId]) -> Vec<ByteEdit> {
    let mut edits = Vec::new();
    let mut prev = None;
    let mut run = None;
    let mut ids = nodes.iter().copied().peekable();
    for child in doc.children(parent) {
        if ids.next_if_eq(&child).is_some() {
            run.get_or_insert(member_start(doc, child));
        } else {
            if let Some(start) = run.take() {
                edits.push(ByteEdit {
                    start,
                    end: member_start(doc, child),
                    insert: String::new(),
                });
                if ids.peek().is_none() {
                    break;
                }
            }
            prev = Some(child);
        }
    }
    if run.is_some() {
        let (start, end) = match prev {
            Some(id) => (
                doc.node(id).end as usize,
                doc.node(*nodes.last().unwrap()).end as usize,
            ),
            None if parent == 0 && doc.dialect == Dialect::Jsonl => (0, doc.src().len()),
            None => (
                doc.node(parent).start as usize + 1,
                doc.node(parent).end as usize - 1,
            ),
        };
        edits.push(ByteEdit {
            start,
            end,
            insert: String::new(),
        });
    }
    edits
}

fn moving(
    doc: &Document,
    ids: &[NodeId],
    target: Option<NodeId>,
    placement: Placement,
) -> Result<Plan, String> {
    let (parent, nodes) = group(doc, ids)?;
    let first = nodes[0];
    let last = *nodes.last().unwrap();
    let (mut anchor, mut position) = match placement {
        Placement::Up => (
            siblings(doc, first).0.ok_or("atBoundary")?,
            Placement::Before,
        ),
        Placement::Down => (siblings(doc, last).1.ok_or("atBoundary")?, Placement::After),
        other => (target.ok_or("invalidTarget")?, other),
    };
    let item = doc.nodes.get(anchor as usize).ok_or("invalidTarget")?;
    let dest = if position == Placement::Inside {
        anchor
    } else {
        item.parent
    };
    if container(doc, dest)? != doc.node(parent).kind
        || nodes
            .iter()
            .any(|&id| id <= anchor && anchor < doc.node(id).next)
    {
        return Err("invalidTarget".into());
    }
    if dest == parent && position == Placement::Inside {
        anchor = doc
            .children(parent)
            .filter(|id| nodes.binary_search(id).is_err())
            .last()
            .ok_or("atBoundary")?;
        position = Placement::After;
    }
    if dest != parent && doc.node(dest).kind == Kind::Object {
        let mut keys = HashSet::new();
        for &id in &nodes {
            if !keys.insert(jsoncore::string_value(doc.key(id).ok_or("invalidTarget")?)) {
                return Err("keyExists".into());
            }
        }
        if doc.children(dest).any(|id| {
            doc.key(id)
                .is_some_and(|k| keys.contains(&jsoncore::string_value(k)))
        }) {
            return Err("keyExists".into());
        }
    }
    let (sep, _) = layout(doc, dest);
    let mut members = String::new();
    for &id in &nodes {
        if !members.is_empty() {
            members.push_str(&sep);
        }
        members.push_str(
            std::str::from_utf8(&doc.src()[member_start(doc, id)..doc.node(id).end as usize])
                .map_err(|_| "invalidValue")?,
        );
    }
    let mut edits = removals(doc, parent, &nodes);
    let (insertion, index) = match position {
        Placement::Before => {
            let at = member_start(doc, anchor);
            members.push_str(&sep);
            (
                ByteEdit {
                    start: at,
                    end: at,
                    insert: members,
                },
                anchor,
            )
        }
        Placement::After => {
            let at = doc.node(anchor).end as usize;
            (
                ByteEdit {
                    start: at,
                    end: at,
                    insert: format!("{sep}{members}"),
                },
                doc.node(anchor).next,
            )
        }
        _ => (append(doc, dest, members, &sep), doc.node(dest).next),
    };
    let removed = nodes
        .iter()
        .filter(|&&id| id < index)
        .map(|&id| doc.node(id).next - id)
        .sum::<u32>();
    edits.push(insertion);
    edits.sort_by_key(|e| (e.start, e.end));
    Ok(Plan {
        edits,
        focus: Some(index - removed),
    })
}

pub fn plan(doc: &Document, op: &TreeOp) -> Result<Plan, String> {
    if matches!(op, TreeOp::Repair) {
        let edits = jsoncore::repair_edits(doc)
            .into_iter()
            .map(|e| {
                Ok(ByteEdit {
                    start: e.start,
                    end: e.end,
                    insert: String::from_utf8(e.text).map_err(|_| "invalidValue")?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if edits.is_empty() {
            return Err("noEdit".into());
        }
        return Ok(Plan { edits, focus: None });
    }
    if !doc.is_valid() && !matches!(op, TreeOp::SetValue { .. } | TreeOp::RenameKey { .. }) {
        return Err("fixTreeFirst".into());
    }
    let plan = match op {
        TreeOp::Merge {
            node,
            value,
            before,
            key,
            replace,
        } => {
            if *node as usize >= doc.nodes.len() || !valid_value(doc, value) {
                return Err("invalidValue".into());
            }
            let n = doc.node(*node);
            if *replace {
                if *node == 0 && doc.dialect == Dialect::Jsonl {
                    return Err("invalidTarget".into());
                }
                Ok(Plan {
                    edits: vec![ByteEdit {
                        start: n.start as usize,
                        end: n.end as usize,
                        insert: value.clone(),
                    }],
                    focus: Some(*node),
                })
            } else if let Some(anchor) = before {
                if *anchor as usize >= doc.nodes.len()
                    || n.kind != Kind::Array
                    || doc.node(*anchor).parent != *node
                {
                    return Err("invalidTarget".into());
                }
                let at = doc.node(*anchor).start as usize;
                Ok(Plan {
                    edits: vec![ByteEdit {
                        start: at,
                        end: at,
                        insert: format!("{value}{}", layout(doc, *node).0),
                    }],
                    focus: Some(*anchor),
                })
            } else {
                add(doc, *node, key, value)
            }
        }
        TreeOp::Bulk { operation } => crate::bulk::plan(doc, operation),
        TreeOp::Add { node, key, value } => add(doc, *node, key, value),
        TreeOp::Move {
            nodes,
            target,
            placement,
        } => moving(doc, nodes, *target, *placement),
        TreeOp::Remove { nodes } => {
            let (parent, nodes) = group(doc, nodes)?;
            Ok(Plan {
                edits: removals(doc, parent, &nodes),
                focus: Some(parent),
            })
        }
        _ => {
            let edit = single(doc, op)?;
            let focus = match op {
                TreeOp::Duplicate { node } => Some(doc.node(*node).next),
                TreeOp::SetValue { node, .. } | TreeOp::RenameKey { node, .. } => Some(*node),
                _ => None,
            };
            Ok(Plan {
                edits: vec![edit],
                focus,
            })
        }
    }?;
    if touches_comments(doc, &plan) {
        return Err("commentBoundary".into());
    }
    if matches!(op, TreeOp::Bulk { .. }) && plan.edits.is_empty() {
        return Err("invalidOperation".into());
    }
    Ok(plan)
}

pub(super) fn touches_comments(doc: &Document, plan: &Plan) -> bool {
    for edit in &plan.edits {
        let first = doc.comments.partition_point(|c| c.end <= edit.start);
        if doc.comments.get(first).is_some_and(|c| c.start < edit.end) {
            return true;
        }
    }
    false
}

/// Number of UTF-16 units in valid UTF-8 `bytes`.
pub fn utf16_len(bytes: &[u8]) -> usize {
    // One unit per character, plus one more for each four-byte character.
    bytes.iter().filter(|&&b| (b & 0xC0) != 0x80).count()
        + bytes.iter().filter(|&&b| b >= 0xF0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(src: &str, pick: &str, make: impl Fn(NodeId) -> TreeOp) -> String {
        let doc = Document::parse(src.as_bytes());
        // Pick the node whose value text equals `pick`.
        let id = (0..doc.nodes.len() as NodeId)
            .find(|&i| doc.text(i) == pick.as_bytes())
            .expect("node not found");
        let e = plan(&doc, &make(id)).unwrap().edits.remove(0);
        format!("{}{}{}", &src[..e.start], e.insert, &src[e.end..])
    }

    const DOC: &str = "{\n  \"a\": 1,\n  \"b\": [10, 20, 30],\n  \"c\": \"x\"\n}";

    #[test]
    fn set_value() {
        assert_eq!(
            apply("{\"a\": 1}", "1", |node| TreeOp::SetValue {
                node,
                text: " 2.50 ".into()
            }),
            "{\"a\": 2.50}"
        );
        assert_eq!(
            apply("{\"a\": 1}", "1", |node| TreeOp::SetValue {
                node,
                text: "hello \"x\"".into()
            }),
            "{\"a\": \"hello \\\"x\\\"\"}"
        );
        assert_eq!(
            apply("{\"a\": 1}", "1", |node| TreeOp::SetValue {
                node,
                text: "[1, 2]".into()
            }),
            "{\"a\": [1, 2]}"
        );
        assert_eq!(
            apply("{\"a\": 1}", "1", |node| TreeOp::SetValue {
                node,
                text: "".into()
            }),
            "{\"a\": \"\"}"
        );
    }

    #[test]
    fn rename_key() {
        assert_eq!(
            apply("{\"a\" : 1}", "1", |node| TreeOp::RenameKey {
                node,
                name: "b \"c\"".into()
            }),
            "{\"b \\\"c\\\"\" : 1}"
        );
        let doc = Document::parse(&b"[1]"[..]);
        assert!(plan(
            &doc,
            &TreeOp::RenameKey {
                node: 1,
                name: "x".into()
            }
        )
        .is_err());
    }

    #[test]
    fn delete_keeps_layout() {
        let del = |pick: &str| apply(DOC, pick, |node| TreeOp::Remove { nodes: vec![node] });
        assert_eq!(del("1"), "{\n  \"b\": [10, 20, 30],\n  \"c\": \"x\"\n}");
        assert_eq!(del("\"x\""), "{\n  \"a\": 1,\n  \"b\": [10, 20, 30]\n}");
        assert_eq!(
            del("20"),
            "{\n  \"a\": 1,\n  \"b\": [10, 30],\n  \"c\": \"x\"\n}"
        );
        assert_eq!(
            del("30"),
            "{\n  \"a\": 1,\n  \"b\": [10, 20],\n  \"c\": \"x\"\n}"
        );
        assert_eq!(
            apply("{\n  \"a\": 1\n}", "1", |node| TreeOp::Remove {
                nodes: vec![node]
            }),
            "{}"
        );
        let doc = Document::parse(&b"[1]"[..]);
        assert!(plan(&doc, &TreeOp::Remove { nodes: vec![0] }).is_err());
    }

    #[test]
    fn duplicate_keeps_layout() {
        let dup = |pick: &str| apply(DOC, pick, |node| TreeOp::Duplicate { node });
        assert_eq!(
            dup("1"),
            "{\n  \"a\": 1,\n  \"a\": 1,\n  \"b\": [10, 20, 30],\n  \"c\": \"x\"\n}"
        );
        assert_eq!(
            dup("\"x\""),
            "{\n  \"a\": 1,\n  \"b\": [10, 20, 30],\n  \"c\": \"x\",\n  \"c\": \"x\"\n}"
        );
        assert_eq!(
            dup("20"),
            "{\n  \"a\": 1,\n  \"b\": [10, 20, 20, 30],\n  \"c\": \"x\"\n}"
        );
        assert_eq!(
            dup("10"),
            "{\n  \"a\": 1,\n  \"b\": [10, 10, 20, 30],\n  \"c\": \"x\"\n}"
        );
    }

    #[test]
    fn utf16_offsets() {
        assert_eq!(utf16_len("aż東🚀".as_bytes()), 5);
        let doc = Document::parse("[\"🚀\", 1]".as_bytes());
        let e = plan(
            &doc,
            &TreeOp::SetValue {
                node: 2,
                text: "2".into(),
            },
        )
        .unwrap()
        .into_editor(&doc)
        .edits
        .remove(0);
        assert_eq!((e.from, e.to), (7, 8));
    }
}

#[cfg(test)]
mod structure_tests {
    use super::*;
    use crate::undo::apply;

    fn run(src: &str, op: TreeOp) -> String {
        run_as(src, op, Dialect::Json)
    }

    fn run_as(src: &str, op: TreeOp, dialect: Dialect) -> String {
        let doc = Document::parse_as(src, dialect);
        let plan = plan(&doc, &op).unwrap();
        let (bytes, inverse) = apply(doc.src(), &plan.edits).unwrap();
        assert_eq!(apply(&bytes, &inverse).unwrap().0, doc.src());
        let next = Document::parse_as(bytes.clone(), dialect);
        assert!(next.is_valid(), "{}", String::from_utf8_lossy(&bytes));
        assert!(plan.focus.unwrap() < next.nodes.len() as u32);
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn merge_uses_the_aligned_sibling() {
        let a = Document::parse("[1,3,4,6]");
        let b = Document::parse("[1,2,3,4,5,6]");
        let diff = jsoncore::diff(&a, &b, 10);
        let (node, before) = diff.changes[1].insertion.unwrap();
        let op = TreeOp::Merge {
            node,
            before,
            key: None,
            replace: false,
            value: "5".into(),
        };
        assert_eq!(run("[1,3,4,6]", op), "[1,3,4,5,6]");
    }

    #[test]
    fn line_edits_round_trip() {
        let edit = |s, op| run_as(s, op, Dialect::Jsonl);
        assert_eq!(edit("", add_to(0, None, "1")), "1");
        assert_eq!(edit("1\n", TreeOp::Duplicate { node: 1 }), "1\n1\n");
        assert_eq!(
            edit(
                "1\r\n2\r\n",
                TreeOp::Move {
                    nodes: vec![2],
                    target: None,
                    placement: Placement::Up
                }
            ),
            "2\r\n1\r\n"
        );
        assert_eq!(edit("1\n2\n", TreeOp::Remove { nodes: vec![1, 2] }), "");
        assert!(plan(
            &Document::parse_as("1", Dialect::Jsonl),
            &add_to(0, None, "[\n1]")
        )
        .is_err());
    }

    #[test]
    fn keep_comments_once_or_block_edit() {
        let src = "[1, /* keep */ 2,]";
        assert_eq!(
            run_as(src, TreeOp::Duplicate { node: 1 }, Dialect::Jsonc),
            "[1, 1, /* keep */ 2,]"
        );
        assert_eq!(
            plan(
                &Document::parse_as(src, Dialect::Jsonc),
                &TreeOp::Remove { nodes: vec![1] }
            )
            .err()
            .unwrap(),
            "commentBoundary"
        );
        assert_eq!(
            run_as(
                "{n:1}",
                TreeOp::SetValue {
                    node: 1,
                    text: "0xff".into()
                },
                Dialect::Json5
            ),
            "{n:0xff}"
        );
    }

    fn add_to(node: NodeId, key: Option<&str>, value: &str) -> TreeOp {
        TreeOp::Add {
            node,
            key: key.map(String::from),
            value: value.into(),
        }
    }

    #[test]
    fn adds_raw_values_to_empty_and_populated_containers() {
        assert_eq!(
            run("{}", add_to(0, Some("a\"🙂"), "1.000")),
            r#"{"a\"🙂":1.000}"#
        );
        assert_eq!(run("[\r\n]", add_to(0, None, "true")), "[\r\n  true\r\n]");
        assert_eq!(
            run("{\n\t\"x\" : 1\n}", add_to(0, Some("y"), "[1,2]")),
            "{\n\t\"x\" : 1,\n\t\"y\" : [1,2]\n}"
        );
        assert_eq!(
            run(r#"{"x":[1, 2]}"#, add_to(1, None, "3e+8")),
            r#"{"x":[1, 2, 3e+8]}"#
        );
        assert!(plan(&Document::parse("{}"), &add_to(0, Some("x"), "oops")).is_err());
        assert!(plan(
            &Document::parse(r#"{"\u0061":1}"#),
            &add_to(0, Some("a"), "false")
        )
        .is_err());
    }

    #[test]
    fn moves_between_matching_parents_without_reencoding() {
        let op = |node, target| TreeOp::Move {
            nodes: vec![node],
            target: Some(target),
            placement: Placement::Inside,
        };
        let s = r#"[{"🚀":1.200,"b":3},{}]"#;
        assert_eq!(run(s, op(2, 4)), r#"[{"b":3},{"🚀":1.200}]"#);
        assert_eq!(run("[[],[2,3]]", op(4, 1)), "[[3],[2]]");
        for (src, node, target) in [
            (r#"[{"a":1},{"\u0061":2}]"#, 2, 3),
            ("[[[]]]", 1, 2),
            ("[1,{}]", 1, 2),
        ] {
            assert!(plan(&Document::parse(src), &op(node, target)).is_err());
        }
    }

    #[test]
    fn all_sibling_subsets_keep_order_and_round_trip() {
        let src = "[1, 2, 3, 4, 5, 6]";
        for mask in 1..64 {
            let nodes: Vec<u32> = (1..=6).filter(|n| mask & (1 << (n - 1)) != 0).collect();
            let rest: Vec<u32> = (1..=6).filter(|n| !nodes.contains(n)).collect();
            let deleted = run(
                src,
                TreeOp::Remove {
                    nodes: nodes.clone(),
                },
            );
            assert_eq!(deleted, format!("{rest:?}"));
            for &target in &rest {
                for placement in [Placement::Before, Placement::After] {
                    let mut expected = rest.clone();
                    let at = expected.iter().position(|&id| id == target).unwrap()
                        + usize::from(placement == Placement::After);
                    expected.splice(at..at, nodes.clone());
                    let result = run(
                        src,
                        TreeOp::Move {
                            nodes: nodes.clone(),
                            target: Some(target),
                            placement,
                        },
                    );
                    assert_eq!(result, format!("{expected:?}"));
                }
            }
        }
    }

    #[test]
    fn refuses_cross_branch_selection_invalid_document_and_boundary() {
        for (src, ids) in [
            ("[[1],[2]]", vec![2, 4]),
            ("[1,]", vec![1]),
            ("[1]", vec![0]),
            ("[]", vec![77]),
        ] {
            assert!(plan(&Document::parse(src), &TreeOp::Remove { nodes: ids }).is_err());
        }
        let up = |node| TreeOp::Move {
            nodes: vec![node],
            target: None,
            placement: Placement::Up,
        };
        assert_eq!(run("[1,2]", up(2)), "[2,1]");
        assert!(plan(&Document::parse("[1,2]"), &up(1)).is_err());
    }
}
