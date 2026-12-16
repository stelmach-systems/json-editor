//! Use the existing line indexes. Keep only the requested page of previews.
use super::*;
use std::ops::Range;
use tree_edit::{ByteEdit, Plan};

const BOM: &[u8] = b"\xef\xbb\xbf";
const ALIGN_LINES: usize = 200_000;
const MERGE_BYTES: usize = 64 * 1024 * 1024;

fn count(open: &Open) -> usize {
    let n = open.lines.line_count();
    n - usize::from(line(open, n - 1) == (&[][..], false))
}

// The terminator is part of the comparison. CRLF and LF are equivalent.
fn line(open: &Open, i: usize) -> (&[u8], bool) {
    let mut bytes = open.line_bytes(i);
    if i == 0 {
        bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
    }
    match bytes.strip_suffix(b"\n") {
        Some(s) => (s.strip_suffix(b"\r").unwrap_or(s), true),
        None => (bytes, false),
    }
}

fn hit(open: &Open, i: usize) -> Hit {
    let offset = open.lines.range(i, 1).start as u32;
    Hit {
        id: open.doc.node_at(offset).unwrap_or(0),
        line: i,
        column: 0,
        path: (i + 1).to_string(),
        in_key: false,
        kind: "line",
        preview: clip(line(open, i).0, MAX_LINE_BYTES),
    }
}

pub fn compare(a: &Open, b: &Open, offset: usize) -> DiffResult {
    let (mut x, mut y) = (count(a), count(b));
    let mut head = 0;
    while head < x.min(y) && line(a, head) == line(b, head) {
        head += 1;
    }
    while x > head && y > head && line(a, x - 1) == line(b, y - 1) {
        x -= 1;
        y -= 1;
    }
    let positional = x - head + (y - head) > ALIGN_LINES;
    let mut out = DiffResult {
        revisions: (a.revision, b.revision),
        rows: vec![],
        added: 0,
        removed: 0,
        changed: 0,
        ranges: vec![],
        positional,
    };
    let mut record = |old: Range<usize>, new: Range<usize>| {
        let skip = offset.saturating_sub(out.added + out.removed + out.changed);
        let pairs = old.len().min(new.len());
        out.changed += pairs;
        out.added += new.len() - pairs;
        out.removed += old.len() - pairs;
        let end = old
            .len()
            .max(new.len())
            .min(skip.saturating_add(MAX_SEARCH_HITS - out.rows.len()));
        if skip >= end {
            return;
        }
        out.ranges.push((new.start, new.end.max(new.start + 1)));
        for i in skip..end {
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
                before: (i < old.len()).then(|| hit(a, old.start + i)),
                after: (i < new.len()).then(|| hit(b, new.start + i)),
            });
        }
    };
    if x == head || y == head {
        record(head..x, head..y);
    } else if positional {
        for i in head..x.min(y) {
            if line(a, i) != line(b, i) {
                record(i..i + 1, i..i + 1);
            }
        }
        let tail = x.min(y);
        record(tail..x, tail..y);
    } else {
        let left: Vec<_> = (head..x).map(|i| line(a, i)).collect();
        let right: Vec<_> = (head..y).map(|i| line(b, i)).collect();
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        let shift = |r: Range<usize>| head + r.start..head + r.end;
        for op in similar::capture_diff_slices_deadline(
            similar::Algorithm::Myers,
            &left,
            &right,
            Some(deadline),
        ) {
            if op.tag() != similar::DiffTag::Equal {
                record(shift(op.old_range()), shift(op.new_range()));
            }
        }
    }
    out
}

pub fn merge(
    src: &Open,
    dst: &Open,
    from: Option<usize>,
    to: usize,
    replace: bool,
) -> Result<Plan, String> {
    let n = count(dst);
    if to > n
        || (replace && to == n)
        || (!replace && from.is_none())
        || from.is_some_and(|i| i >= count(src))
    {
        return Err("mergeConflict".into());
    }
    let bytes = dst.doc.src();
    let range = dst.lines.range(to, usize::from(replace));
    let start = range
        .start
        .max(if bytes.starts_with(BOM) { BOM.len() } else { 0 });
    let end = range.end.max(start);
    let mut insert = String::new();
    if let Some(i) = from {
        let (body, terminated) = line(src, i);
        if body.len() > MERGE_BYTES {
            return Err("tooLarge".into());
        }
        let eol = if dst.line_bytes(to).ends_with(b"\r\n")
            || (!dst.line_bytes(to).ends_with(b"\n")
                && dst.line_bytes(to.saturating_sub(1)).ends_with(b"\r\n"))
        {
            "\r\n"
        } else {
            "\n"
        };
        if to == n && n > 0 && !bytes.ends_with(b"\n") {
            insert.push_str(eol);
        }
        insert.push_str(std::str::from_utf8(body).map_err(|_| "invalidValue")?);
        if terminated || end < bytes.len() {
            insert.push_str(eol);
        }
    }
    let size = bytes.len() - (end - start) + insert.len();
    if end - start > MERGE_BYTES
        || size
            > if dst.editable {
                MAX_EDITABLE_BYTES
            } else {
                1_000_000_000
            }
    {
        return Err("tooLarge".into());
    }
    Ok(Plan {
        edits: vec![ByteEdit { start, end, insert }],
        focus: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn open(s: &str) -> Open {
        Open::new(s.as_bytes().to_vec(), false)
    }

    #[test]
    fn native_merge_beyond_editor_limit_is_reversible() {
        let mut bytes = b"[1,\r\n".to_vec();
        bytes.resize(MAX_EDITABLE_BYTES + 1, b' ');
        bytes.extend_from_slice(b"2]");
        let mut dst = Open::new(bytes.clone(), false);
        dst.tree_editable = true;
        bytes[1] = b'3';
        let src = Open::new(bytes, false);
        let diff = compare(&src, &dst, 0);
        assert_eq!(diff.changed, 1);
        let edit = merge(&src, &dst, Some(0), 0, true).unwrap();
        assert_eq!(edit.edits[0].insert, "[3,\r\n");
        let next = undo::change(&dst, Some(tree_edit::TreeOp::Prepared(edit)), None).unwrap();
        assert_eq!(next.doc.src(), src.doc.src());
        let back = undo::change(&next, None, Some(undo::Direction::Undo)).unwrap();
        assert_eq!(back.doc.src(), dst.doc.src());
    }

    #[test]
    fn pages_and_positional_fallback() {
        let a = open(&"1\n".repeat(100_001));
        let b = open(&"2\n".repeat(100_001));
        let page = compare(&a, &b, 99_999);
        assert!(page.positional);
        assert_eq!((page.changed, page.rows.len()), (100_001, 2));
        assert_eq!(page.rows[0].before.as_ref().unwrap().line, 99_999);
        assert!(compare(&a, &b, usize::MAX).rows.is_empty());
    }

    #[test]
    fn single_splice_preserves_endings_bom_and_undo() {
        for (src, dst, from, to, replace, want) in [
            ("1\n3\n", "9\r\n2\r\n", Some(1), 1, true, "9\r\n3\r\n"),
            ("1\n2", "1", Some(1), 1, false, "1\n2"),
            ("1", "\u{feff}2\n3", Some(0), 0, false, "\u{feff}1\n2\n3"),
            ("", "\u{feff}2\n3", None, 0, true, "\u{feff}3"),
            ("\u{feff}1", "\u{feff}", Some(0), 0, false, "\u{feff}1"),
        ] {
            let plan = merge(&open(src), &open(dst), from, to, replace).unwrap();
            let (bytes, reverse) = undo::apply(dst.as_bytes(), &plan.edits).unwrap();
            assert_eq!(bytes, want.as_bytes());
            assert_eq!(undo::apply(&bytes, &reverse).unwrap().0, dst.as_bytes());
        }
        assert!(merge(&open("1"), &open("2"), Some(usize::MAX), 0, true).is_err());
    }
}
