//! Per-tab history for files outside CodeMirror. Store only inverse byte
//! splices. A new revision shares the older entries until it is published.
use super::*;
use std::collections::VecDeque;
use tree_edit::{ByteEdit, Plan};

const LIMIT: usize = 100;
const BUDGET: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Undo,
    Redo,
}

struct Step {
    target: u32,
    plan: Plan,
}

#[derive(Default, Clone)]
pub struct History {
    undo: VecDeque<Arc<Step>>,
    redo: VecDeque<Arc<Step>>,
}

pub fn apply(src: &[u8], edits: &[ByteEdit]) -> Result<(Vec<u8>, Vec<ByteEdit>), String> {
    let mut end = 0;
    let mut len = src.len();
    for edit in edits {
        if edit.start < end || edit.start > edit.end || edit.end > src.len() {
            return Err("invalidTarget".into());
        }
        len = len - (edit.end - edit.start) + edit.insert.len();
        end = edit.end;
    }
    if len > jsoncore::MAX_LEN {
        return Err("tooLarge".into());
    }
    let mut bytes = Vec::with_capacity(len);
    let mut reverse = Vec::with_capacity(edits.len());
    let mut cursor = 0;
    for edit in edits {
        bytes.extend_from_slice(&src[cursor..edit.start]);
        let start = bytes.len();
        bytes.extend_from_slice(edit.insert.as_bytes());
        reverse.push(ByteEdit {
            start,
            end: bytes.len(),
            insert: std::str::from_utf8(&src[edit.start..edit.end])
                .map_err(|_| "invalidValue")?
                .to_owned(),
        });
        cursor = edit.end;
    }
    bytes.extend_from_slice(&src[cursor..]);
    Ok((bytes, reverse))
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push(stack: &mut VecDeque<Arc<Step>>, target: u32, plan: Plan) {
        stack.push_front(Arc::new(Step { target, plan }));
        let mut size = 0;
        let mut count = 0;
        for edit in stack.iter().take(LIMIT) {
            size += edit
                .plan
                .edits
                .iter()
                .map(|e| e.insert.len() + std::mem::size_of::<ByteEdit>())
                .sum::<usize>();
            if size > BUDGET && count > 0 {
                break;
            }
            count += 1;
        }
        // Keep even one unusually large deletion undoable.
        stack.truncate(count);
    }
}

// Native formatting uses the existing index. The old bytes become one undo step.
fn layout(doc: &Document, minify: bool, indent: Option<String>) -> Result<Plan, String> {
    const MAX: usize = 256 * 1024 * 1024;
    if !doc.is_valid() {
        return Err("fixTreeFirst".into());
    }
    let src = doc.src();
    if src.len() > MAX {
        return Err("largeOutput".into());
    }
    let indent = indent
        .filter(|s| matches!(s.as_str(), "  " | "    " | "\t"))
        .unwrap_or_else(|| detect_indent(src));
    let style = if minify {
        Style::Minified
    } else {
        Style::Pretty(&indent)
    };
    let bytes = jsoncore::format_limited(doc, style, "", MAX).ok_or("largeOutput")?;
    let mut insert = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    if let Some(i) = src.iter().position(|&b| matches!(b, b'\r' | b'\n')) {
        if src[i] == b'\r' {
            let crlf = src.get(i + 1) == Some(&b'\n');
            if crlf && insert.len() + insert.matches('\n').count() > MAX {
                return Err("largeOutput".into());
            }
            insert = insert
                .replace("\r\n", "\n")
                .replace('\n', if crlf { "\r\n" } else { "\r" });
        }
    }
    let start = if src.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
    if insert.as_bytes() == &src[start..] {
        return Err("noEdit".into());
    }
    Ok(Plan {
        edits: vec![ByteEdit {
            start,
            end: src.len(),
            insert,
        }],
        focus: None,
    })
}

pub fn change(
    old: &Open,
    op: Option<tree_edit::TreeOp>,
    direction: Option<Direction>,
) -> Result<Open, String> {
    if old.editable || !old.tree_editable {
        return Err("treeBusy".into());
    }
    let mut history = old.history.clone();
    let (step, back) = match (op, direction) {
        (Some(op), None) => {
            history.redo.clear();
            (
                Arc::new(Step {
                    target: old.state_id,
                    plan: match op {
                        tree_edit::TreeOp::Prepared(plan) => plan,
                        tree_edit::TreeOp::Layout { minify, indent } => {
                            layout(&old.doc, minify, indent)?
                        }
                        _ => tree_edit::plan(&old.doc, &op)?,
                    },
                }),
                &mut history.undo,
            )
        }
        (None, Some(Direction::Undo)) => (
            history.undo.pop_front().ok_or("atBoundary")?,
            &mut history.redo,
        ),
        (None, Some(Direction::Redo)) => (
            history.redo.pop_front().ok_or("atBoundary")?,
            &mut history.undo,
        ),
        _ => return Err("invalidTarget".into()),
    };
    let plan = &step.plan;
    let (bytes, reverse) = apply(old.doc.src(), &plan.edits)?;
    let focus = plan
        .edits
        .first()
        .and_then(|e| old.doc.node_at(e.start as u32));
    History::push(
        back,
        old.state_id,
        Plan {
            edits: reverse,
            focus,
        },
    );
    let mut next = Open::parse(bytes, false, old.doc.dialect);
    if direction.is_none() && old.doc.is_valid() && !next.doc.is_valid() {
        return Err("invalidValue".into());
    }
    next.tree_editable = true;
    if direction.is_some() {
        next.state_id = step.target;
    }
    next.history = history;
    next.focus = plan.focus;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_edit::TreeOp;
    fn large(src: &str) -> Open {
        let mut open = Open::new(src.as_bytes().to_vec(), false);
        open.tree_editable = true;
        open
    }
    #[test]
    fn repair_is_exactly_one_reversible_native_step() {
        let before = large("{\r\n  \"x\": True, \"id\": 9007199254740993,\r\n}");
        let after = change(&before, Some(TreeOp::Repair), None).unwrap();
        assert_eq!(
            after.doc.src(),
            b"{\r\n  \"x\": true, \"id\": 9007199254740993\r\n}"
        );
        let undone = change(&after, None, Some(Direction::Undo)).unwrap();
        assert_eq!(undone.doc.src(), before.doc.src());
    }

    #[test]
    fn native_layout_keeps_bom_crlf_and_undo() {
        let before = large("\u{feff}[1.200,\r\n2]");
        let pretty = change(
            &before,
            Some(TreeOp::Layout {
                minify: false,
                indent: Some("  ".into()),
            }),
            None,
        )
        .unwrap();
        assert_eq!(
            pretty.doc.src(),
            "\u{feff}[\r\n  1.200,\r\n  2\r\n]".as_bytes()
        );
        let reverted = change(&pretty, None, Some(Direction::Undo)).unwrap();
        assert_eq!(reverted.doc.src(), before.doc.src());
    }

    #[test]
    fn undo_redo_and_branch_are_lossless() {
        let orig = large("\u{feff}[\r\n  1.00,\r\n  \"🐈\",\r\n  3e+8,\r\n  4\r\n]");
        let next = change(&orig, Some(TreeOp::Remove { nodes: vec![1, 3] }), None).unwrap();
        assert_eq!(
            next.doc.src(),
            "\u{feff}[\r\n  \"🐈\",\r\n  4\r\n]".as_bytes()
        );
        let reverted = change(&next, None, Some(Direction::Undo)).unwrap();
        assert_eq!(reverted.doc.src(), orig.doc.src());
        assert_eq!(orig.state_id, reverted.state_id);
        assert_ne!(orig.revision, reverted.revision);
        assert!(reverted.history.can_redo());
        let repeat = change(&reverted, None, Some(Direction::Redo)).unwrap();
        assert_eq!(repeat.doc.src(), next.doc.src());
        assert_eq!(repeat.state_id, next.state_id);
        let branch = change(&reverted, Some(TreeOp::Duplicate { node: 1 }), None).unwrap();
        assert!(!branch.history.can_redo());
        assert!(branch.history.can_undo());
        assert!(!orig.history.can_undo());
    }
    #[test]
    fn history_stores_only_changed_bytes_and_caps_steps() {
        let mut open = large("[0,1]");
        for i in 1..=110 {
            open = change(
                &open,
                Some(TreeOp::SetValue {
                    node: 1,
                    text: i.to_string(),
                }),
                None,
            )
            .unwrap();
        }
        assert_eq!(open.history.undo.len(), 100);
        assert_eq!(open.history.undo[0].plan.edits[0].insert, "109");
        open.tree_editable = false;
        assert!(change(&open, None, Some(Direction::Undo)).is_err());
    }
}
