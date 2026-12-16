//! Change only whitespace. Emit original punctuation and comments in source
//! order, using the index for string, key and scalar token boundaries.
use crate::{Dialect, Document, Kind, Style};

pub fn format(doc: &Document, style: Style, prefix: &str, limit: usize) -> Option<Vec<u8>> {
    let src = doc.src();
    let lines = doc.dialect == Dialect::Jsonl;
    let pretty = style != Style::Minified;
    let mut out = Vec::with_capacity(src.len().min(limit));
    let mut cursor = 0;
    let mut depth = 0usize;
    let mut next = usize::from(lines);
    let mut comments = doc.comments.iter().peekable();
    let mut prev = 0;
    let mut hard_break = false;
    let mut original_break = false;
    while cursor < src.len() {
        let ws = crate::dialect::whitespace(&src[cursor..]);
        if ws != 0 {
            original_break |= matches!(src[cursor], b'\r' | b'\n');
            cursor += ws;
            continue;
        }
        let start = cursor;
        let mut token = src[cursor];
        let comment = comments.peek().is_some_and(|c| c.start == cursor);
        if comment {
            cursor = comments.next()?.end;
        } else if let Some(node) = doc.nodes.get(next) {
            if node.key_start as usize == cursor {
                cursor += doc.key(next as u32)?.len();
                token = b'k';
            } else if node.start as usize == cursor {
                if matches!(node.kind, Kind::Object | Kind::Array) {
                    cursor += 1;
                } else {
                    cursor = node.end as usize;
                    token = b'v';
                }
                next += 1;
            } else {
                cursor += 1;
            }
        } else {
            cursor += 1;
        }
        let close = matches!(token, b']' | b'}');
        if close {
            depth = depth.checked_sub(1)?;
        }
        let opened = matches!(prev, b'[' | b'{');
        let newline = hard_break
            || (lines && original_break)
            || (pretty
                && !lines
                && (if comment {
                    original_break || opened
                } else {
                    (close && !opened)
                        || (!close && (opened || prev == b','))
                        || (prev == b'/' && original_break)
                }));
        if newline && !out.is_empty() {
            out.push(b'\n');
            if let Style::Pretty(indent) = style {
                if !lines {
                    if out
                        .len()
                        .checked_add(prefix.len())?
                        .checked_add(depth.checked_mul(indent.len())?)?
                        > limit
                    {
                        return None;
                    }
                    out.extend_from_slice(prefix.as_bytes());
                    for _ in 0..depth {
                        out.extend_from_slice(indent.as_bytes());
                    }
                }
            }
        } else if pretty
            && !out.is_empty()
            && (matches!(prev, b':' | b',') || comment || prev == b'/')
        {
            out.push(b' ');
        }
        if cursor <= start || out.len() + (cursor - start) > limit {
            return None;
        }
        out.extend_from_slice(&src[start..cursor]);
        hard_break = comment && src[start..cursor].starts_with(b"//");
        original_break = false;
        if matches!(token, b'[' | b'{') {
            depth += 1;
        }
        prev = token;
    }
    if src.ends_with(b"\n") {
        out.push(b'\n');
    }
    (out.len() <= limit).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_comments_without_modifying_tokens() {
        let s="// intro\n{n/* key */: +.25, // price\n quoted:'https://test',nested:[1,2,], /*end*/}\n";
        let d = Document::parse_as(s, Dialect::Json5);
        assert!(d.is_valid(), "{:?}", d.diagnostics);
        for style in [Style::Pretty("  "), Style::Minified] {
            let bytes = crate::format(&d, style).unwrap();
            let after = Document::parse_as(bytes, Dialect::Json5);
            assert!(after.is_valid());
            assert_eq!(after.comments.len(), 4);
            for (a, b) in d.comments.iter().zip(&after.comments) {
                assert_eq!(&d.src()[a.clone()], &after.src()[b.clone()]);
            }
            assert_eq!(after.text(1), b"+.25");
            assert_eq!(after.text(2), b"'https://test'");
            assert_eq!(crate::format(&after, style).unwrap(), after.src());
        }
    }

    #[test]
    fn records_are_not_wrapped_or_joined() {
        let d = Document::parse_as(
            " { \"k\" : [ 1 , 2 ] } \r\nnull\r\n\"test\"\n",
            Dialect::Jsonl,
        );
        assert!(d.is_valid());
        assert_eq!(
            crate::format(&d, Style::Pretty("  ")).unwrap(),
            b"{\"k\": [1, 2]}\nnull\n\"test\"\n"
        );
        assert_eq!(
            crate::format(&d, Style::Minified).unwrap(),
            b"{\"k\":[1,2]}\nnull\n\"test\"\n"
        );
    }
}
