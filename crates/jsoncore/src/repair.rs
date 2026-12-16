//! Fixes common mistakes with the smallest possible text edits, so the parts
//! of the file that were already fine do not change at all.

use crate::{is_json_number, Document, Problem};
use memchr::memchr2;

/// Result of [`repair`].
pub struct Repaired {
    pub text: Vec<u8>,
    /// Number of individual fixes applied.
    pub fixed: usize,
    /// Diagnostics still present afterwards (problems that need a human).
    pub remaining: usize,
}

pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: Vec<u8>,
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t')
}

/// Offset just past the last non-whitespace byte before `offset`.
fn after_previous_token(src: &[u8], offset: usize) -> usize {
    let mut i = offset.min(src.len());
    while i > 0 && is_ws(src[i - 1]) {
        i -= 1;
    }
    i
}

/// End of the quoted token starting at `start`, and whether it is closed.
fn string_end(src: &[u8], start: usize) -> (usize, bool) {
    let quote = src[start];
    let mut j = start + 1;
    loop {
        match memchr2(quote, b'\\', &src[j.min(src.len())..]) {
            Some(n) if src[j + n] == b'\\' => j = (j + n + 2).min(src.len()),
            Some(n) => return (j + n + 1, true),
            None => return (src.len(), false),
        }
    }
}

fn bare_end(src: &[u8], start: usize) -> usize {
    let mut j = start;
    while j < src.len()
        && !(src[j] == b'/' && matches!(src.get(j + 1), Some(b'/' | b'*')))
        && !matches!(src[j], b',' | b':' | b']' | b'}' | b'[' | b'{' | b'"') && !is_ws(src[j])
    {
        j += 1;
    }
    j.max(start + 1).min(src.len())
}

/// `'it\'s "x"'` -> `"it's \"x\""`.
fn requote(token: &[u8], closed: bool) -> Vec<u8> {
    let inner = &token[1..token.len() - usize::from(closed)];
    let mut out = Vec::with_capacity(inner.len() + 2);
    out.push(b'"');
    let mut i = 0;
    while i < inner.len() {
        match inner[i] {
            b'\\' if inner.get(i + 1) == Some(&b'\'') => {
                out.push(b'\'');
                i += 2;
            }
            b'\\' if i + 1 < inner.len() => {
                out.extend_from_slice(&inner[i..i + 2]);
                i += 2;
            }
            b'"' => {
                out.extend_from_slice(b"\\\"");
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    out.push(b'"');
    out
}

fn quote_bare(token: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(token.len() + 2);
    out.push(b'"');
    for &b in token {
        if b == b'"' || b == b'\\' {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b'"');
    out
}

/// `.5` -> `0.5`, `1.` -> `1.0`, `+1` -> `1`, `007` -> `7`, `0x1F` -> `31`.
/// Anything else that is not a number becomes a string so no digits are lost.
fn fix_number(token: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(token);
    let (neg, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(&text)),
    };
    let mut candidate = String::new();
    if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        if let Ok(v) = u64::from_str_radix(hex, 16) {
            candidate = v.to_string();
        }
    } else {
        let (int, rest) = match body.find(['.', 'e', 'E']) {
            Some(i) => body.split_at(i),
            None => (body, ""),
        };
        let int = int.trim_start_matches('0');
        candidate.push_str(if int.is_empty() { "0" } else { int });
        if let Some(frac) = rest.strip_prefix('.') {
            let digits = frac.chars().take_while(char::is_ascii_digit).count();
            candidate.push('.');
            candidate.push_str(if digits == 0 { "0" } else { &frac[..digits] });
            candidate.push_str(&frac[digits..]);
        } else {
            candidate.push_str(rest);
        }
    }
    if neg {
        candidate.insert(0, '-');
    }
    if !candidate.is_empty() && is_json_number(candidate.as_bytes()) {
        candidate.into_bytes()
    } else {
        quote_bare(token)
    }
}

fn edit_for(src: &[u8], offset: usize, problem: Problem, tail: usize) -> Option<Edit> {
    let insert = |at: usize, text: &[u8]| Some(Edit { start: at, end: at, text: text.to_vec() });
    let at = offset.min(src.len());
    match problem {
        Problem::TrailingComma => {
            let p = after_previous_token(src, at);
            (p > 0 && src[p - 1] == b',').then(|| Edit { start: p - 1, end: p, text: Vec::new() })
        }
        Problem::MissingComma => insert(after_previous_token(src, at), b","),
        Problem::MissingColon => insert(after_previous_token(src, at), b":"),
        Problem::MissingValue => {
            let p = after_previous_token(src, at);
            let prev = p.checked_sub(1).map(|i| src[i]);
            if src.get(at) == Some(&b',') && matches!(prev, Some(b',' | b'[' | b'{') | None) {
                // A doubled or leading comma: drop it.
                Some(Edit { start: at, end: at + 1, text: Vec::new() })
            } else {
                insert(p, if prev == Some(b':') { b" null" } else { b"null" })
            }
        }
        Problem::SingleQuotedString => {
            let (end, closed) = string_end(src, at);
            Some(Edit { start: at, end, text: requote(&src[at..end], closed) })
        }
        Problem::UnquotedKey => {
            let end = bare_end(src, at);
            Some(Edit { start: at, end, text: quote_bare(&src[at..end]) })
        }
        Problem::Comment => {
            let end = if src.get(at + 1) == Some(&b'/') {
                let eol = memchr::memchr(b'\n', &src[at..]).map_or(src.len(), |n| at + n);
                let line_start = src[..at].iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
                if eol < src.len() && src[line_start..at].iter().all(|&b| b == b' ' || b == b'\t') {
                    // The comment has a line to itself: remove the whole line.
                    return Some(Edit { start: line_start, end: eol + 1, text: Vec::new() });
                }
                eol
            } else {
                memchr::memmem::find(&src[at + 2..], b"*/").map_or(src.len(), |n| at + 2 + n + 2)
            };
            Some(Edit { start: at, end, text: Vec::new() })
        }
        // A single-quoted string is closed by its own rewrite above.
        Problem::UnterminatedString if src.get(at) == Some(&b'\'') => None,
        Problem::UnterminatedString => insert(src.len(), b"\""),
        Problem::UnterminatedComment => None,
        Problem::UnclosedContainer => insert(tail, if src[at] == b'{' { b"}" } else { b"]" }),
        Problem::MismatchedClose => {
            Some(Edit { start: at, end: at + 1, text: vec![if src[at] == b'}' { b']' } else { b'}' }] })
        }
        Problem::InvalidEscape | Problem::InvalidUnicodeEscape | Problem::InvalidUtf8 => None,
        Problem::UnescapedControl => Some(Edit {
            start: at, end: at + 1, text: format!("\\u{:04x}", src[at]).into_bytes(),
        }),
        Problem::InvalidNumber => {
            let end = bare_end(src, at);
            Some(Edit { start: at, end, text: fix_number(&src[at..end]) })
        }
        Problem::InvalidLiteral => {
            let end = bare_end(src, at);
            let text: &[u8] = match &src[at..end] {
                b"True" | b"TRUE" => b"true",
                b"False" | b"FALSE" => b"false",
                _ => b"null",
            };
            Some(Edit { start: at, end, text: text.to_vec() })
        }
        Problem::UnexpectedCharacter
        | Problem::ContentAfterRoot
        | Problem::EmptyDocument
        | Problem::EmptyRecord
        | Problem::UnexpectedBom => None,
    }
}

/// One non-overlapping pass, suitable for previews and native undo.
pub fn repair_edits(doc: &Document) -> Vec<Edit> {
    if doc.dialect != crate::Dialect::Json { return vec![]; }
    let src = doc.src();
    // Closing brackets go right after the last token, before any final
    // newline, unless an unterminated string or comment swallows the tail.
    let swallowed = doc
        .diagnostics
        .iter()
        .any(|d| matches!(d.problem, Problem::UnterminatedString | Problem::UnterminatedComment));
    let tail = if swallowed { src.len() } else { after_previous_token(src, src.len()) };
    let mut edits: Vec<Edit> =
        doc.diagnostics.iter().filter_map(|d| edit_for(src, d.offset as usize, d.problem, tail)).collect();
    // Stable: edits at the same offset keep the parser's order, which is what
    // makes closers appended at the end of the file come out innermost first.
    edits.sort_by_key(|e| e.start);
    let mut end = 0;
    edits.retain(|e| {
        if e.start < end || &src[e.start..e.end] == e.text.as_slice() { return false; }
        end = e.end;
        true
    });
    edits
}

fn repair_once(doc: &Document) -> (Vec<u8>, usize) {
    let src = doc.src();
    let edits = repair_edits(doc);
    let mut out = Vec::with_capacity(src.len() + edits.len());
    let mut pos = 0;
    let mut applied = 0;
    for e in &edits {
        out.extend_from_slice(&src[pos..e.start]);
        out.extend_from_slice(&e.text);
        pos = e.end;
        applied += 1;
    }
    out.extend_from_slice(&src[pos..]);
    (out, applied)
}

/// Applies every safe fix. Text that had no problem is left byte for byte.
pub fn repair(doc: &Document) -> Repaired {
    if doc.dialect != crate::Dialect::Json {
        return Repaired {
            text: doc.src().to_vec(),
            fixed: 0,
            remaining: doc.diagnostics.len(),
        };
    }
    let (mut text, mut fixed) = repair_once(doc);
    // A fix can uncover the next problem (a closed string reveals a missing
    // bracket), so repeat a few times while progress is made.
    for _ in 0..4 {
        let next = Document::parse(text.clone());
        if next.is_valid() {
            return Repaired { text, fixed, remaining: 0 };
        }
        let (again, applied) = repair_once(&next);
        if applied == 0 || again == text {
            return Repaired { text, fixed, remaining: next.diagnostics.len() };
        }
        text = again;
        fixed += applied;
    }
    let remaining = Document::parse(text.clone()).diagnostics.len();
    Repaired { text, fixed, remaining }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(src: &str) -> String {
        let r = repair(&Document::parse(src.as_bytes()));
        assert_eq!(r.remaining, 0, "still broken: {}", String::from_utf8_lossy(&r.text));
        String::from_utf8(r.text).unwrap()
    }

    #[test]
    fn preserves_ambiguous_escapes_and_numbers_touching_comments() {
        assert_eq!(fix("[1/*note*/,true//ok\n]"), "[1,true\n]");
        assert_eq!(fix("\"a\tb\n\""), r#""a\u0009b\u000a""#);
        let r = repair(&Document::parse(r#""\q\uXY""#));
        assert_eq!(r.text, br#""\q\uXY""#);
        assert_eq!(r.remaining, 2);
    }

    #[test]
    fn minimal_edits() {
        assert_eq!(fix("[1, 2,]"), "[1, 2]");
        assert_eq!(fix("[1, 2,\n]"), "[1, 2\n]");
        assert_eq!(fix("{\"a\": 1\n  \"b\": 2}"), "{\"a\": 1,\n  \"b\": 2}");
        assert_eq!(fix("{\"a\" 1}"), "{\"a\": 1}");
        assert_eq!(fix("{a: 1, b_c: 2}"), "{\"a\": 1, \"b_c\": 2}");
        assert_eq!(fix("{'a': 'it\\'s \"x\"'}"), "{\"a\": \"it's \\\"x\\\"\"}");
        assert_eq!(fix("[True, False, None, undefined]"), "[true, false, null, null]");
        assert_eq!(fix("[.5, 1., +2, 007, 0x1F, -.5]"), "[0.5, 1.0, 2, 7, 31, -0.5]");
        assert_eq!(fix("[1] // done"), "[1] ");
        assert_eq!(fix("{/* a */\"a\": 1}"), "{\"a\": 1}");
        assert_eq!(fix("{\"a\":}"), "{\"a\": null}");
        assert_eq!(fix("[1,,2]"), "[1,2]");
        assert_eq!(fix("[,1]"), "[1]");
    }

    #[test]
    fn closes_what_was_left_open() {
        assert_eq!(fix("{\"a\": [1, 2"), "{\"a\": [1, 2]}");
        assert_eq!(fix("{\"a\": [1, 2,"), "{\"a\": [1, 2]}");
        assert_eq!(fix("{\"a\": \"abc"), "{\"a\": \"abc\"}");
        assert_eq!(fix("{\"a\": 'abc"), "{\"a\": \"abc\"}");
        assert_eq!(fix("{\"a\":"), "{\"a\": null}");
        assert_eq!(fix("{\"a\": [1, 2}"), "{\"a\": [1, 2]}");
        // The final newline stays the final byte.
        assert_eq!(fix("{\n  \"a\": [1\n"), "{\n  \"a\": [1]}\n");
        assert_eq!(fix("[\n  1,\n  // note\n  2\n]"), "[\n  1,\n  2\n]");
    }

    #[test]
    fn untouched_text_is_preserved() {
        let src = "{\n    \"id\": 9123372036854000123,\n    \"v\": 2.370,\n    'k': [1, 2,],\n}\n";
        assert_eq!(
            fix(src),
            "{\n    \"id\": 9123372036854000123,\n    \"v\": 2.370,\n    \"k\": [1, 2]\n}\n"
        );
        // A valid document is returned unchanged.
        let ok = "{ \"a\" : [ 1 ,2 ] }";
        let r = repair(&Document::parse(ok.as_bytes()));
        assert_eq!((r.text.as_slice(), r.fixed), (ok.as_bytes(), 0));
    }

    #[test]
    fn reports_what_it_cannot_fix() {
        let r = repair(&Document::parse(&b"{\"a\": hello world}"[..]));
        assert!(r.remaining > 0);
        let r = repair(&Document::parse(&b"[1] [2]"[..]));
        assert!(r.remaining > 0);
    }

    #[test]
    fn never_panics_on_prefixes() {
        let src = "{'k': [01, {x: 'y\\'', \"q\": tru}, // c\n /* z */ -1.e+3,], \"z\": nul,,}";
        for n in 0..=src.len() {
            if src.is_char_boundary(n) {
                let _ = repair(&Document::parse(&src.as_bytes()[..n]));
            }
        }
    }
}
