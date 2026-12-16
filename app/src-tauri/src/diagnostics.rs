use super::*;
use std::collections::HashSet;

// Duplicate names are legal syntax. Keep them out of the parser's error list,
// so formatting, navigation and lossless edits remain available.
#[derive(Default)]
pub(super) struct Warnings {
    pub count: usize,
    pub nodes: Vec<NodeId>,
}

pub(super) fn duplicates(doc: &Document) -> Warnings {
    let mut result = Warnings::default();
    let mut seen = HashSet::new();
    for (id, node) in doc.nodes.iter().enumerate() {
        if node.kind != Kind::Object || node.next as usize <= id + 2 {
            continue;
        }
        seen.clear();
        for child in doc.children(id as NodeId) {
            let Some(token) = doc.key(child) else {
                continue;
            };
            if !seen.insert(jsoncore::string_value(token)) {
                result.count += 1;
                if result.nodes.len() < MAX_DIAGNOSTICS_SENT {
                    result.nodes.push(child);
                }
            }
        }
        // Avoid clearing a huge, retained table for each subsequent small object.
        if seen.capacity() > 4096 {
            seen = HashSet::new();
        }
    }
    result.nodes.sort_unstable();
    result
}

pub(super) fn collect(open: &Open) -> Vec<DiagnosticInfo> {
    let mut out = Vec::new();
    let mut locations = Vec::new();
    let mut add = |offset, problem, repairable, node| {
        let (line, byte_col) = open.lines.line_col(offset);
        locations.push((line, byte_col, out.len()));
        out.push(DiagnosticInfo {
            line,
            column: 0,
            problem,
            repairable,
            node,
        });
    };
    for d in open.doc.diagnostics.iter().take(MAX_DIAGNOSTICS_SENT) {
        add(
            d.offset,
            problem_name(d.problem),
            open.doc.dialect == Dialect::Json && d.problem.repairable(),
            None,
        );
    }
    for &id in &open.warnings.nodes {
        add(open.doc.node(id).key_start, "duplicateKey", false, Some(id));
    }
    // A minified document can have hundreds of warnings on a single long line.
    // Count each UTF-16 prefix once, even when errors are reported out of order.
    locations.sort_unstable();
    let (mut last, mut start, mut units) = (0, 0, 0);
    for (line, col, index) in locations {
        if !open.editable { out[index].column = col as usize; continue; }
        if last != line {
            (last, start, units) = (line, 0, 0);
        }
        let bytes = open.line_bytes(line);
        let end = (col as usize).min(bytes.len());
        units += String::from_utf8_lossy(&bytes[start..end])
            .encode_utf16()
            .count();
        start = end;
        out[index].column = units;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compares_decoded_names_only_within_the_same_object() {
        let src = r#"{"🚀":1,"a":2,"nested":{"a":3,"A":4},"\u0061":5,"a":6}"#;
        let open = Open::new(src.as_bytes().to_vec(), true);
        assert!(open.doc.is_valid());
        let issues = collect(&open);
        assert_eq!(open.warnings.count, 2);
        assert_eq!(
            issues[0].column,
            src.split(r#""\u0061"#)
                .next()
                .unwrap()
                .encode_utf16()
                .count()
        );
        assert_eq!(open.doc.text(issues[1].node.unwrap()), b"6");
    }
    #[test]
    fn counts_all_but_limits_the_payload() {
        let open = Open::new(
            format!("{{{}\"a\":0}}", "\"a\":0,".repeat(500)).into_bytes(),
            false,
        );
        assert_eq!(open.warnings.count, 500);
        assert_eq!(collect(&open).len(), MAX_DIAGNOSTICS_SENT);
    }
}
