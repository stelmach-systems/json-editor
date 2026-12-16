//! Optional syntax. Strict JSON remains the default for all library callers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dialect {
    #[default]
    Json,
    Jsonc,
    Json5,
    Jsonl,
    Yaml,
    Toml,
    Xml,
}

impl Dialect {
    pub fn from_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "yaml" | "yml" => Self::Yaml,
            "toml" => Self::Toml,
            "xml" => Self::Xml,
            "jsonc" => Self::Jsonc,
            "json5" => Self::Json5,
            "jsonl" | "ndjson" => Self::Jsonl,
            _ => Self::Json,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Xml => "xml",
            Self::Json => "json",
            Self::Jsonc => "jsonc",
            Self::Json5 => "json5",
            Self::Jsonl => "jsonl",
        }
    }

    /// Syntax and validation are provided by the source editor for these formats.
    pub fn source_only(self) -> bool {
        matches!(self, Self::Yaml | Self::Toml | Self::Xml)
    }

    pub fn comments(self) -> bool {
        matches!(self, Self::Jsonc | Self::Json5)
    }
}

pub(crate) fn whitespace(src: &[u8]) -> usize {
    match src {
        [b' ' | b'\t' | b'\r' | b'\n' | 11 | 12, ..] => 1,
        [0xc2, 0xa0, ..] => 2,
        [0xe1, 0x9a, 0x80, ..]
        | [0xe2, 0x80, 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf, ..]
        | [0xe2, 0x81, 0x9f, ..]
        | [0xe3, 0x80, 0x80, ..]
        | [0xef, 0xbb, 0xbf, ..] => 3,
        _ => 0,
    }
}

pub(crate) fn identifier(raw: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(raw) else {
        return false;
    };
    let mut chars = text.chars();
    let mut first = true;
    while let Some(mut c) = chars.next() {
        if c == '\\' {
            if chars.next() != Some('u') {
                return false;
            }
            let mut value = 0;
            for _ in 0..4 {
                let Some(d) = chars.next().and_then(|d| d.to_digit(16)) else {
                    return false;
                };
                value = value * 16 + d;
            }
            let Some(ch) = char::from_u32(value) else {
                return false;
            };
            c = ch;
        }
        let ok = matches!(c, '_' | '$')
            || if first {
                unicode_ident::is_xid_start(c)
            } else {
                unicode_ident::is_xid_continue(c) || matches!(c, '\u{200c}' | '\u{200d}')
            };
        if !ok {
            return false;
        }
        first = false;
    }
    !first
}

pub(crate) fn number(raw: &[u8]) -> bool {
    let s = match raw {
        [b'+' | b'-', rest @ ..] => rest,
        _ => raw,
    };
    if matches!(s, b"Infinity" | b"NaN") {
        return true;
    }
    if let [b'0', b'x' | b'X', digits @ ..] = s {
        return !digits.is_empty() && digits.iter().all(u8::is_ascii_hexdigit);
    }
    let digits = |bytes: &[u8]| bytes.iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = digits(s);
    if i > 1 && s[0] == b'0' {
        return false;
    }
    if s.get(i) == Some(&b'.') {
        let n = digits(&s[i + 1..]);
        if n == 0 && i == 0 {
            return false;
        }
        i += 1 + n;
    }
    if i == 0 {
        return false;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(s.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let n = digits(&s[i..]);
        if n == 0 {
            return false;
        }
        i += n;
    }
    i == s.len()
}

/// Numeric projection for table sorting and JSONPath comparisons only.
/// Source and semantic diff keep the original precision.
pub fn number_value(raw: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(raw).ok()?;
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        if hex.is_empty() {
            return None;
        }
        let value = hex.chars().try_fold(0.0, |acc, digit| {
            digit.to_digit(16).map(|d| acc * 16.0 + f64::from(d))
        })?;
        return Some(if text.starts_with('-') { -value } else { value });
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{find_in, json_path, string_value, Document, Problem, SearchField};

    #[test]
    fn modes_are_independent() {
        let s = "{\"x\":1, // explanation\n}";
        assert!(!Document::parse(s).is_valid());
        for mode in [Dialect::Jsonc, Dialect::Json5] {
            assert!(Document::parse_as(s, mode).is_valid());
            assert!(!Document::parse_as("/* missing", mode).is_valid());
            assert!(!Document::parse_as("[1,,]", mode).is_valid());
        }
        assert!(!Document::parse_as("{key:'x'}", Dialect::Jsonc).is_valid());
        assert!(!Document::parse_as("[.25,NaN]", Dialect::Jsonc).is_valid());
    }
    #[test]
    fn incomplete_edits_keep_index_and_formatter_safe() {
        for s in [
            "{key:'a\\\nb',more: [0x1,2,],// line\nlast:{}}",
            "{\"a\":1}\n{\"a\":\"b\"}\n",
            "{\"a\"/*comment*/:1,}",
        ] {
            for dialect in [Dialect::Jsonc, Dialect::Json5, Dialect::Jsonl] {
                for end in 0..=s.len() {
                    let doc = Document::parse_as(&s[..end], dialect);
                    for i in 0..doc.nodes.len() as u32 {
                        let _ = (doc.text(i), doc.key(i));
                    }
                    assert_eq!(crate::repair(&doc).text, doc.src());
                    if doc.is_valid() {
                        let out = crate::format(&doc, crate::Style::Minified).unwrap();
                        assert!(Document::parse_as(out, dialect).is_valid());
                    }
                }
            }
        }
    }

    #[test]
    fn json5_keys_numbers_and_escapes() {
        let s="{_id:0xFa, $a:+42., π: -.5e3, \\u0061: 'it\\'s\\x20ok\\\r\n!', nested: [Infinity, -Infinity, +NaN,],}";
        let doc = Document::parse_as(s, Dialect::Json5);
        assert!(doc.is_valid(), "{:?}", doc.diagnostics);
        assert_eq!(json_path(&doc, "$.a", 10).unwrap(), [4]);
        assert_eq!(string_value(doc.text(4)), "it's ok!");
        assert!(!Document::parse(s).is_valid());
        for invalid in [
            "{2x:0}", "{a-b:1}", "{a:01}", "-", "0x", "+.e1", "'\\x0g'", "'\\9'", "'\\04'", "NaNx",
            "foo",
        ] {
            assert!(
                !Document::parse_as(invalid, Dialect::Json5).is_valid(),
                "{invalid}"
            );
        }
    }
    #[test]
    fn json5_numbers_filter_and_compare_by_value() {
        let doc = Document::parse_as("[{n:0x10},{n:-0x20},{n:+.5}]", Dialect::Json5);
        assert_eq!(json_path(&doc, "$[?(@.n > 1)]", 10).unwrap(), [1]);
        assert_eq!(json_path(&doc, "$[?(@.n < 0)]", 10).unwrap(), [3]);
        let decimal = Document::parse(r#"[{"n":16},{"n":-32},{"n":0.5}]"#);
        assert!(crate::diff(&doc, &decimal, 10).changes.is_empty());
        let special = Document::parse_as("[NaN, Infinity, -Infinity, 0x11]", Dialect::Json5);
        assert_eq!(
            crate::diff(&special, &Document::parse("[0,0,0,0]"), 10)
                .changes
                .len(),
            4
        );
    }

    #[test]
    fn broken_records_do_not_consume_following_lines() {
        let s = "{\"x\":1}\n\n\"oops\n{\"x\":2}\r\nfalse\n";
        let d = Document::parse_as(s, Dialect::Jsonl);
        assert_eq!(d.diagnostics.len(), 2);
        assert_eq!(d.diagnostics[0].problem, Problem::EmptyRecord);
        assert_eq!(d.diagnostics[0].offset, 8);
        let hit = json_path(&d, "$[-2].x", 10).unwrap();
        assert_eq!(d.text(hit[0]), b"2");
        assert_eq!(d.path(hit[0]).len(), 3);
        assert!(!Document::parse_as("1 2\n", Dialect::Jsonl).is_valid());
        assert!(!Document::parse_as("\u{feff}1\n", Dialect::Jsonl).is_valid());
        assert!(Document::parse_as("1\ntrue\nnull\n[]", Dialect::Jsonl).is_valid());
        assert!(!Document::parse("1\ntrue").is_valid());
    }
    #[test]
    fn search_scopes_exclude_comments_and_partial_tokens() {
        let s = r#"{"match" /* match */ : "match", "b": "match"}"#;
        let d = Document::parse_as(s, Dialect::Jsonc);
        let find = |field, range| find_in(&d, "match", false, 200, field, range).total;
        assert_eq!(find(SearchField::Values, 0..s.len()), 2);
        assert_eq!(find(SearchField::Keys, 0..s.len()), 1);
        assert_eq!(find(SearchField::All, 10..21), 0);
        assert_eq!(find(SearchField::All, 22..29), 1);
        assert_eq!(find(SearchField::All, 22..28), 0);
    }
}
