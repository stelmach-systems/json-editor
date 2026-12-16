//! Re-indenting and minifying without touching any key or value text.

use crate::{Document, Kind, NodeId};

/// Whitespace style for [`format`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style<'a> {
    /// One member per line, nested levels indented by this string.
    Pretty(&'a str),
    /// No whitespace at all.
    Minified,
}

/// Rewrites only the whitespace between tokens. Keys, strings, numbers and
/// literals are copied byte for byte, so `1.0`, `2.370` and long integers
/// survive. Returns `None` when the document has diagnostics: formatting a
/// broken document would have to guess (and would drop comments).
pub fn format(doc: &Document, style: Style) -> Option<Vec<u8>> {
    format_limited(doc, style, "", usize::MAX)
}

/// Bound each line's indentation before allocating it. A compact, deeply
/// nested array can otherwise expand to gigabytes of whitespace.
pub fn format_limited(doc: &Document, style: Style, prefix: &str, limit: usize) -> Option<Vec<u8>> {
    if !doc.is_valid() {
        return None;
    }
    if doc.dialect != crate::Dialect::Json {
        return crate::extended::format(doc, style, prefix, limit);
    }
    let src = doc.src();
    let mut out = Vec::with_capacity(match style {
        Style::Pretty(_) => src.len() + src.len() / 4,
        Style::Minified => src.len(),
    });
    // Open containers: (index of the first node after the container, had a child).
    let mut stack: Vec<(NodeId, bool)> = Vec::new();

    let newline = |out: &mut Vec<u8>, depth: usize| -> Option<()> {
        if let Style::Pretty(indent) = style {
            if out.len().checked_add(prefix.len())?.checked_add(depth.checked_mul(indent.len())?)? >= limit {
                return None;
            }
            out.push(b'\n');
            out.extend_from_slice(prefix.as_bytes());
            for _ in 0..depth {
                out.extend_from_slice(indent.as_bytes());
            }
        }
        Some(())
    };
    let close = |out: &mut Vec<u8>, stack: &mut Vec<(NodeId, bool)>, kind: Kind| -> Option<()> {
        let (_, had_child) = stack.pop().expect("close without open");
        if had_child {
            newline(out, stack.len())?;
        }
        out.push(if kind == Kind::Object { b'}' } else { b']' });
        Some(())
    };

    // Kinds of the open containers, parallel to `stack`.
    let mut kinds: Vec<Kind> = Vec::new();
    for id in 0..doc.nodes.len() as NodeId {
        while let Some(&(end, _)) = stack.last() {
            if end > id {
                break;
            }
            close(&mut out, &mut stack, kinds.pop().unwrap())?;
        }
        if let Some(top) = stack.last_mut() {
            if top.1 {
                out.push(b',');
            }
            top.1 = true;
            newline(&mut out, stack.len())?;
        }
        if let Some(key) = doc.key(id) {
            out.extend_from_slice(key);
            out.extend_from_slice(if style == Style::Minified { b":" } else { b": " });
        }
        let node = doc.node(id);
        match node.kind {
            Kind::Object | Kind::Array => {
                out.push(if node.kind == Kind::Object { b'{' } else { b'[' });
                stack.push((node.next, false));
                kinds.push(node.kind);
            }
            _ => out.extend_from_slice(doc.text(id)),
        }
    }
    while let Some(kind) = kinds.pop() {
        close(&mut out, &mut stack, kind);
    }
    if matches!(style, Style::Pretty(_)) && src.ends_with(b"\n") {
        out.push(b'\n');
    }
    (out.len() <= limit).then_some(out)
}

/// Indentation the document already uses: the leading whitespace of its
/// first indented line. Falls back to two spaces.
pub fn detect_indent(src: &[u8]) -> String {
    for line in src.split(|&b| b == b'\n').skip(1).take(200) {
        let ws = line.iter().take_while(|&&b| b == b' ' || b == b'\t').count();
        if ws > 0 && ws < line.len() && line[ws] != b'\r' {
            if line[0] == b'\t' {
                return "\t".to_string();
            }
            return " ".repeat(ws.min(8));
        }
    }
    "  ".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(src: &str, style: Style) -> String {
        String::from_utf8(format(&Document::parse(src.as_bytes()), style).unwrap()).unwrap()
    }

    #[test]
    fn indent_selected_value_and_limit_expansion() {
        let doc = Document::parse("[1]");
        assert_eq!(format_limited(&doc, Style::Pretty("  "), "\t", 100).unwrap(), b"[\n\t  1\n\t]");
        let deep = Document::parse(format!("{}{}", "[".repeat(5000), "]".repeat(5000)));
        assert!(format_limited(&deep, Style::Pretty("  "), "", 20000).is_none());
    }

    #[test]
    fn pretty_keeps_value_text() {
        let src = r#"{"b":1.0,"a":[2.370,9123372036854000123,"x y",{}],"e":[],"b":null}"#;
        let out = fmt(src, Style::Pretty("  "));
        assert_eq!(
            out,
            "{\n  \"b\": 1.0,\n  \"a\": [\n    2.370,\n    9123372036854000123,\n    \"x y\",\n    {}\n  ],\n  \"e\": [],\n  \"b\": null\n}"
        );
        // Round trip: minifying the pretty output gives the original back.
        assert_eq!(fmt(&out, Style::Minified), src);
    }

    #[test]
    fn scalars_empty_and_tabs() {
        assert_eq!(fmt(" 42 ", Style::Pretty("  ")), "42");
        assert_eq!(fmt("[ ]", Style::Pretty("  ")), "[]");
        assert_eq!(fmt("[[1]]\n", Style::Pretty("\t")), "[\n\t[\n\t\t1\n\t]\n]\n");
        assert_eq!(fmt("{ \"a\" : { \"b\" : [ 1 , 2 ] } }", Style::Minified), "{\"a\":{\"b\":[1,2]}}");
    }

    #[test]
    fn refuses_broken_documents() {
        assert!(format(&Document::parse(&b"[1,]"[..]), Style::Minified).is_none());
    }

    #[test]
    fn idempotent() {
        let src = "{\n    \"a\": [1, 2],\n    \"b\": {\"c\": true}\n}\n";
        let once = fmt(src, Style::Pretty("    "));
        assert_eq!(fmt(&once, Style::Pretty("    ")), once);
    }

    #[test]
    fn indent_detection() {
        assert_eq!(detect_indent(b"{\n    \"a\": 1\n}"), "    ");
        assert_eq!(detect_indent(b"{\n\t\"a\": 1\n}"), "\t");
        assert_eq!(detect_indent(b"{\"a\":1}"), "  ");
        assert_eq!(detect_indent(b"{\r\n\r\n  \"a\": 1\r\n}"), "  ");
    }
}
