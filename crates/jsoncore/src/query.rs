//! Finding elements: plain text over keys and values, and JSONPath.
//!
//! Supported JSONPath: `$`, `.key`, `['key']`, `["key"]`, `[n]`, `[-n]`,
//! `[a:b:step]`, `[0,2]`, `*`, `[*]`, recursive descent `..key` / `..*` / `..[n]`, and
//! filters `[?(@.a.b == 1)]` with `== != < <= > >=`, or `[?(@.a)]` for
//! "has this member". Combine tests with `!`, `&&`, `||` and parentheses.

use crate::{Document, Kind, NodeId};
use std::borrow::Cow;

/// The string a JSON string token denotes, with escapes resolved.
/// Accepts the token with its quotes; malformed escapes are kept as written.
pub fn string_value(token: &[u8]) -> Cow<'_, str> {
    let inner = match token {
        [b'"', mid @ .., b'"'] | [b'\'', mid @ .., b'\''] => mid,
        other => other,
    };
    if !inner.contains(&b'\\') {
        return String::from_utf8_lossy(inner);
    }
    let text = String::from_utf8_lossy(inner);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    let hex4 = |chars: &mut std::str::Chars| -> Option<u32> {
        let digits: String = chars.clone().take(4).collect();
        if digits.len() != 4 {
            return None;
        }
        let v = u32::from_str_radix(&digits, 16).ok()?;
        for _ in 0..4 {
            chars.next();
        }
        Some(v)
    };
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('v') => out.push('\x0b'),
            Some('0') => out.push('\0'),
            Some('\n' | '\u{2028}' | '\u{2029}') => {}
            Some('\r') => {
                if chars.as_str().starts_with('\n') {
                    chars.next();
                }
            }
            Some('x') => {
                let mut next = chars.clone();
                if let (Some(a), Some(b)) = (
                    next.next().and_then(|c| c.to_digit(16)),
                    next.next().and_then(|c| c.to_digit(16)),
                ) {
                    out.push((a * 16 + b) as u8 as char);
                    chars = next;
                } else {
                    out.push_str("\\x");
                }
            }
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('u') => match hex4(&mut chars) {
                Some(hi @ 0xD800..=0xDBFF) => {
                    // A surrogate pair is written as two \u escapes.
                    let mut ahead = chars.clone();
                    let lo = (ahead.next() == Some('\\') && ahead.next() == Some('u'))
                        .then(|| hex4(&mut ahead))
                        .flatten()
                        .filter(|lo| (0xDC00..=0xDFFF).contains(lo));
                    match lo.and_then(|lo| char::from_u32(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00))) {
                        Some(ch) => {
                            out.push(ch);
                            chars = ahead;
                        }
                        None => out.push('\u{FFFD}'),
                    }
                }
                Some(v) => out.push(char::from_u32(v).unwrap_or('\u{FFFD}')),
                None => out.push_str("\\u"),
            },
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    Cow::Owned(out)
}

/// One place where the search text occurs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextHit {
    pub node: NodeId,
    /// The match is in the member's key rather than its value.
    pub in_key: bool,
    pub offset: u32,
}

/// Result of [`find_text`]: the first hits and the total number of matches.
pub struct TextSearch {
    pub hits: Vec<TextHit>,
    pub total: usize,
}

fn find_from(src: &[u8], from: usize, needle: &[u8], ignore_case: bool) -> Option<usize> {
    if !ignore_case {
        return memchr::memmem::find(&src[from..], needle).map(|n| from + n);
    }
    // ASCII case-insensitive: jump between candidates for the first byte.
    let (lo, hi) = (needle[0].to_ascii_lowercase(), needle[0].to_ascii_uppercase());
    let mut at = from;
    while at + needle.len() <= src.len() {
        let n = memchr::memchr2(lo, hi, &src[at..=src.len() - needle.len()])?;
        at += n;
        if src[at..at + needle.len()].eq_ignore_ascii_case(needle) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// Searches keys and scalar values for `needle`. Runs over the raw text, so
/// it costs one pass over the file regardless of how many elements it has.
/// A container is never a hit by itself: only its members are.
pub fn find_text(doc: &Document, needle: &str, ignore_case: bool, limit: usize) -> TextSearch {
    find_in(
        doc,
        needle,
        ignore_case,
        limit,
        SearchField::All,
        0..doc.src().len(),
    )
}

#[derive(Clone, Copy, PartialEq)]
pub enum SearchField {
    All,
    Keys,
    Values,
}

/// Search raw key and scalar tokens wholly or partially inside a byte range.
/// Each match must fit inside both its token and the supplied range.
pub fn find_in(
    doc: &Document,
    needle: &str,
    ignore_case: bool,
    limit: usize,
    field: SearchField,
    range: std::ops::Range<usize>,
) -> TextSearch {
    let mut result = TextSearch {
        hits: Vec::new(),
        total: 0,
    };
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return result;
    }
    let src = &doc.src()[..range.end.min(doc.src().len())];
    let mut from = range.start;
    if from >= src.len() {
        return result;
    }

    while let Some(at) = find_from(src, from, needle, ignore_case) {
        from = at + 1;
        let Some(node) = doc.node_at(at as u32) else { continue };
        let n = doc.node(node);
        let in_key = (at as u32) < n.start;
        // Do not skip descendants when the match is between container tokens.
        if !in_key && matches!(n.kind, Kind::Object | Kind::Array) {
            continue;
        }
        // Count each token at most once, even for excluded fields or a match
        // in a comment between the key and the value.
        from = from
            .max(if in_key { n.start } else { n.end } as usize)
            .min(src.len());
        if in_key {
            if field == SearchField::Values
                || doc
                    .key(node)
                    .is_none_or(|key| at + needle.len() > n.key_start as usize + key.len())
            {
                continue;
            }
        } else if field == SearchField::Keys || at + needle.len() > n.end as usize {
            continue;
        }
        result.total += 1;
        if result.hits.len() < limit {
            result.hits.push(TextHit { node, in_key, offset: at as u32 });
        }
    }
    result
}

#[derive(Debug, PartialEq)]
enum Literal {
    Number(Vec<u8>),
    Text(String),
    Bool(bool),
    Null,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, PartialEq)]
enum Selector {
    Key(String),
    Index(i64),
    Slice(Option<i64>, Option<i64>, i64),
    Union(Vec<Selector>),
    Wildcard,
    Filter(Expr),
}

#[derive(Debug, PartialEq)]
enum Field {
    Key(String),
    Index(i64),
}

#[derive(Debug, PartialEq)]
enum Expr {
    Test(Vec<Field>, Option<(Op, Literal)>),
    Not(Box<Expr>),
    All(Vec<Expr>),
    Any(Vec<Expr>),
}

#[derive(Debug, PartialEq)]
struct Step {
    /// `..`: apply the selector to every descendant as well.
    recursive: bool,
    selector: Selector,
}

struct PathParser<'a> {
    s: &'a [u8],
    i: usize,
}

impl PathParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        if self.s[self.i..].starts_with(token.as_bytes()) {
            self.i += token.len();
            true
        } else {
            false
        }
    }

    fn err<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what} at position {}", self.i + 1))
    }

    fn name(&mut self) -> Result<String, String> {
        let start = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'$' || c >= 0x80) {
            self.i += 1;
        }
        if self.i == start {
            return self.err("expected a key name");
        }
        Ok(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
    }

    fn quoted(&mut self) -> Result<String, String> {
        let quote = self.s[self.i];
        let start = self.i;
        self.i += 1;
        while let Some(c) = self.peek() {
            if c == b'\\' {
                self.i += 2;
            } else if c == quote {
                self.i += 1;
                return Ok(string_value(&self.s[start..self.i]).into_owned());
            } else {
                self.i += 1;
            }
        }
        self.i = start;
        self.err("unterminated string")
    }

    fn integer(&mut self) -> Result<Option<i64>, String> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
        }
        if self.i == start {
            return Ok(None);
        }
        match std::str::from_utf8(&self.s[start..self.i]).ok().and_then(|t| t.parse().ok()) {
            Some(v) => Ok(Some(v)),
            None => self.err("invalid number"),
        }
    }

    fn expression(&mut self, depth: usize) -> Result<Expr, String> {
        let mut alternatives = Vec::new();
        loop {
            let mut terms = vec![self.term(depth)?];
            self.skip_ws();
            while self.eat("&&") {
                terms.push(self.term(depth)?);
                self.skip_ws();
            }
            alternatives.push(if terms.len() == 1 { terms.pop().unwrap() } else { Expr::All(terms) });
            if !self.eat("||") { break; }
        }
        Ok(if alternatives.len() == 1 { alternatives.pop().unwrap() } else { Expr::Any(alternatives) })
    }

    fn term(&mut self, depth: usize) -> Result<Expr, String> {
        if depth > 32 { return self.err("filter nested too deeply"); }
        self.skip_ws();
        if self.eat("!") {
            return Ok(Expr::Not(Box::new(self.term(depth + 1)?)));
        }
        if self.eat("(") {
            let expr = self.expression(depth + 1)?;
            if !self.eat(")") { return self.err("expected )"); }
            return Ok(expr);
        }
        if !self.eat("@") { return self.err("expected @"); }
        let mut keys = Vec::new();
        loop {
            if self.eat(".") {
                keys.push(Field::Key(self.name()?));
            } else if self.eat("[") {
                self.skip_ws();
                keys.push(match self.peek() {
                    Some(b'\'' | b'"') => Field::Key(self.quoted()?),
                    _ => match self.integer()? {
                        Some(i) => Field::Index(i),
                        None => return self.err("expected a key or an index"),
                    },
                });
                self.skip_ws();
                if !self.eat("]") { return self.err("expected ]"); }
            } else { break; }
        }
        self.skip_ws();
        let op = [("==", Op::Eq), ("!=", Op::Ne), ("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt)]
            .into_iter()
            .find(|(t, _)| self.eat(t))
            .map(|(_, op)| op);
        let test = match op {
            None => None,
            Some(op) => {
                self.skip_ws();
                let literal = match self.peek() {
                    Some(b'"' | b'\'') => Literal::Text(self.quoted()?),
                    _ if self.eat("true") => Literal::Bool(true),
                    _ if self.eat("false") => Literal::Bool(false),
                    _ if self.eat("null") => Literal::Null,
                    _ => {
                        let start = self.i;
                        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E')) {
                            self.i += 1;
                        }
                        let token = &self.s[start..self.i];
                        if !crate::is_json_number(token) {
                            return self.err("expected a value to compare with");
                        }
                        Literal::Number(token.to_vec())
                    }
                };
                Some((op, literal))
            }
        };
        self.skip_ws();
        Ok(Expr::Test(keys, test))
    }

    fn bracket(&mut self) -> Result<Selector, String> {
        let mut parts = vec![self.part()?];
        while self.eat(",") { parts.push(self.part()?); }
        if !self.eat("]") { return self.err("expected ]"); }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Selector::Union(parts) })
    }

    fn part(&mut self) -> Result<Selector, String> {
        self.skip_ws();
        let selector = match self.peek() {
            Some(b'*') => {
                self.i += 1;
                Selector::Wildcard
            }
            Some(b'\'' | b'"') => Selector::Key(self.quoted()?),
            Some(b'?') => {
                self.i += 1;
                Selector::Filter(self.expression(0)?)
            }
            _ => {
                let first = self.integer()?;
                self.skip_ws();
                if self.eat(":") {
                    self.skip_ws();
                    let end = self.integer()?;
                    self.skip_ws();
                    let step = if self.eat(":") {
                        self.skip_ws();
                        self.integer()?.unwrap_or(1)
                    } else { 1 };
                    if step == 0 { return self.err("slice step cannot be zero"); }
                    Selector::Slice(first, end, step)
                } else {
                    match first {
                        Some(i) => Selector::Index(i),
                        None => return self.err("expected an index, a quoted key, * or a filter"),
                    }
                }
            }
        };
        self.skip_ws();
        Ok(selector)
    }

    fn parse(&mut self) -> Result<Vec<Step>, String> {
        self.skip_ws();
        if !self.eat("$") {
            return self.err("a path must start with $");
        }
        let mut steps = Vec::new();
        while self.i < self.s.len() {
            let recursive = self.eat("..");
            let selector = if self.eat("[") {
                self.bracket()?
            } else {
                if !recursive && !self.eat(".") {
                    return self.err("expected . or [");
                }
                if self.eat("*") {
                    Selector::Wildcard
                } else {
                    Selector::Key(self.name()?)
                }
            };
            steps.push(Step { recursive, selector });
        }
        Ok(steps)
    }
}

fn member(doc: &Document, parent: NodeId, key: &str) -> Option<NodeId> {
    if doc.node(parent).kind != Kind::Object {
        return None;
    }
    doc.children(parent).find(|&c| doc.key(c).is_some_and(|k| string_value(k) == key))
}

fn element(doc: &Document, node: NodeId, mut i: i64) -> Option<NodeId> {
    if doc.node(node).kind != Kind::Array { return None; }
    if i < 0 { i += doc.children(node).count() as i64; }
    doc.children(node).nth(usize::try_from(i).ok()?)
}

fn passes(doc: &Document, node: NodeId, expr: &Expr) -> bool {
    let (keys, test) = match expr {
        Expr::All(terms) => return terms.iter().all(|t| passes(doc, node, t)),
        Expr::Any(terms) => return terms.iter().any(|t| passes(doc, node, t)),
        Expr::Not(term) => return !passes(doc, node, term),
        Expr::Test(keys, test) => (keys, test),
    };
    let mut cur = node;
    for key in keys {
        let next = match key {
            Field::Key(k) => member(doc, cur, k),
            Field::Index(i) => element(doc, cur, *i),
        };
        match next {
            Some(next) => cur = next,
            None => return false,
        }
    }
    let Some((op, literal)) = test else { return true };
    let text = doc.text(cur);
    let ordering = match (doc.node(cur).kind, literal) {
        (Kind::Number, Literal::Number(want)) => {
            (!text.ends_with(b"NaN")).then(|| crate::compare_numbers(text, want))
        }
        (Kind::String, Literal::Text(want)) => Some(string_value(text).as_ref().cmp(want.as_str())),
        (Kind::True, Literal::Bool(want)) => Some(true.cmp(want)),
        (Kind::False, Literal::Bool(want)) => Some(false.cmp(want)),
        (Kind::Null, Literal::Null) => Some(std::cmp::Ordering::Equal),
        // Different types are never equal and cannot be ordered.
        _ => return *op == Op::Ne,
    };
    let Some(ordering) = ordering else { return false };
    match op {
        Op::Eq => ordering.is_eq(),
        Op::Ne => ordering.is_ne(),
        Op::Lt => ordering.is_lt(),
        Op::Le => ordering.is_le(),
        Op::Gt => ordering.is_gt(),
        Op::Ge => ordering.is_ge(),
    }
}

fn select(doc: &Document, node: NodeId, selector: &Selector, out: &mut Vec<NodeId>, limit: usize) {
    let room = limit - out.len();
    if room == 0 { return; }
    match selector {
        Selector::Key(key) => out.extend(member(doc, node, key)),
        Selector::Wildcard => out.extend(doc.children(node).take(room)),
        Selector::Filter(expr) => out.extend(doc.children(node).filter(|&c| passes(doc, c, expr)).take(room)),
        Selector::Index(i) => out.extend(element(doc, node, *i)),
        Selector::Union(parts) => {
            for part in parts {
                select(doc, node, part, out, limit);
                if out.len() == limit { break; }
            }
        }
        Selector::Slice(from, to, step) if doc.node(node).kind == Kind::Array => {
            let len = doc.children(node).count() as i64;
            let bound = |v: i64| if v < 0 { len + v } else { v };
            if *step > 0 {
                let a = from.map(bound).unwrap_or(0).clamp(0, len) as usize;
                let b = to.map(bound).unwrap_or(len).clamp(0, len) as usize;
                out.extend(doc.children(node).skip(a).take(b.saturating_sub(a)).step_by(*step as usize).take(room));
            } else {
                // Children are forward-only. Walk just the requested span once,
                // then reverse only the bounded result, even for [::-1].
                let a = from.map(bound).unwrap_or(len - 1).clamp(-1, len - 1);
                let b = to.map(bound).unwrap_or(-1).clamp(-1, len - 1);
                if a <= b { return; }
                let stride = step.unsigned_abs() as usize;
                let count = room.min(1 + (a - b - 1) as usize / stride);
                let low = a as usize - (count - 1) * stride;
                let start = out.len();
                out.extend(doc.children(node).skip(low).step_by(stride).take(count));
                out[start..].reverse();
            }
        }
        Selector::Slice(..) => {}
    }
}

/// Evaluates a JSONPath expression. `Err` carries a message for the user.
/// At most `limit` nodes are kept at any step. Recursive matches are deduplicated in document order.
pub fn json_path(doc: &Document, path: &str, limit: usize) -> Result<Vec<NodeId>, String> {
    evaluate(doc, path, limit, false)
}

/// Reject partial results, including intermediate steps, before display or export.
pub fn json_path_checked(doc: &Document, path: &str, limit: usize) -> Result<Vec<NodeId>, String> {
    evaluate(doc, path, limit, true)
}

fn evaluate(doc: &Document, path: &str, budget: usize, checked: bool) -> Result<Vec<NodeId>, String> {
    let steps = PathParser { s: path.as_bytes(), i: 0 }.parse()?;
    if checked && budget == 0 && doc.root().is_some() { return Err("queryLimit".into()); }
    let mut current: Vec<NodeId> = doc.root().into_iter().take(budget).collect();
    let mut steps = steps.iter().peekable();
    while let Some(step) = steps.next() {
        // Stream a wildcard directly into a following field lookup. Even a
        // very wide array can then produce a small, complete result.
        let field = if !step.recursive && matches!(step.selector, Selector::Wildcard)
            && matches!(steps.peek(), Some(Step { recursive: false, selector: Selector::Key(_) })) {
            steps.next()
        } else { None };
        let strict = checked || steps.peek().is_some();
        let limit = budget.saturating_add(usize::from(strict));
        let mut next = Vec::new();
        for &node in &current {
            if step.recursive {
                // A node and all its descendants are one contiguous id range.
                for id in node..doc.node(node).next {
                    select(doc, id, &step.selector, &mut next, limit);
                    if next.len() >= limit {
                        break;
                    }
                }
            } else if let Some(field) = field {
                for child in doc.children(node) {
                    select(doc, child, &field.selector, &mut next, limit);
                    if next.len() >= limit { break; }
                }
            } else {
                select(doc, node, &step.selector, &mut next, limit);
            }
            if next.len() >= limit {
                if strict { return Err("queryLimit".into()); }
                next.truncate(limit);
                break;
            }
        }
        if step.recursive {
            // Overlapping subtrees can yield the same node more than once.
            next.sort_unstable();
            next.dedup();
        }
        current = next;
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = r#"{
      "store": {
        "book": [
          {"title": "A", "price": 8.95, "tags": ["x"], "isbn": "1"},
          {"title": "B", "price": 12.99, "tags": []},
          {"title": "C \"q\"", "price": 22, "stock": null, "ok": true}
        ],
        "bike": {"price": 19.95, "first name": "Zoë"}
      }
    }"#;

    fn q(path: &str) -> Vec<String> {
        let doc = Document::parse(DOC.as_bytes());
        json_path(&doc, path, 1000).unwrap().into_iter().map(|id| String::from_utf8_lossy(doc.text(id)).into_owned()).collect()
    }

    #[test]
    fn child_index_slice_wildcard() {
        assert_eq!(q("$.store.bike.price"), ["19.95"]);
        assert_eq!(q("$['store']['bike'][\"first name\"]"), ["\"Zoë\""]);
        assert_eq!(q("$.store.book[0].title"), ["\"A\""]);
        assert_eq!(q("$.store.book[-1].price"), ["22"]);
        assert_eq!(q("$.store.book[0:2].title"), ["\"A\"", "\"B\""]);
        assert_eq!(q("$.store.book[1:].price"), ["12.99", "22"]);
        assert_eq!(q("$.store.book[:-2].title"), ["\"A\""]);
        assert_eq!(q("$.store.book[*].price"), ["8.95", "12.99", "22"]);
        assert_eq!(q("$.store.bike.*").len(), 2);
        assert_eq!(q("$.store.book[9]"), Vec::<String>::new());
        assert_eq!(q("$.nope.deeper"), Vec::<String>::new());
        assert_eq!(q("$").len(), 1);
    }

    #[test]
    fn unions_stride_and_boolean_filters() {
        assert_eq!(q("$.store.book[2, 0].price"), ["22", "8.95"]);
        assert_eq!(q("$.store.book[0]['price','title']"), ["8.95", "\"A\""]);
        assert_eq!(q("$.store.book[::-2].price"), ["22", "8.95"]);
        assert_eq!(q("$.store.book[-1:-3:-1].price"), ["22", "12.99"]);
        assert_eq!(q("$.store.book[::2].price"), ["8.95", "22"]);
        assert_eq!(q("$.store.book[?(@.tags[-1] == 'x' || @.price > 12 && !@.stock)].price"), ["8.95","12.99"]);
        assert_eq!(q("$.store.book[?(!(@.isbn || @.stock))].price"), ["12.99"]);
        let doc = Document::parse("[0,1,2,3,4]");
        assert_eq!(json_path(&doc, "$[::-1]", 2).unwrap(), [5,4]);
        assert_eq!(json_path(&doc, "$[::-9223372036854775808]", 5).unwrap(), [5]);
        assert!(json_path(&doc, "$", 0).unwrap().is_empty());
        for path in ["$[::0]", "$[1,]", "$[?@ &&]", "$[?@[]]"] {
            assert!(json_path(&doc, path, 1).is_err());
        }
        assert!(json_path(&doc, &format!("$[?{}@]", "!".repeat(500)), 1).is_err());
    }

    #[test]
    fn recursive_descent() {
        assert_eq!(q("$..price"), ["8.95", "12.99", "22", "19.95"]);
        assert_eq!(q("$..book[0].title"), ["\"A\""]);
        assert_eq!(q("$..tags[*]"), ["\"x\""]);
        assert_eq!(q("$.store..title").len(), 3);
    }

    #[test]
    fn exact_decimal_filter() {
        let doc = Document::parse("[9007199254740992,9007199254740993,9007199254740993.0]");
        assert_eq!(json_path(&doc, "$[?(@ == 9007199254740993)]", 10).unwrap(), [2,3]);
        assert_eq!(json_path(&doc, "$[?(@ < 9007199254740993)]", 10).unwrap(), [1]);
    }

    #[test]
    fn filters() {
        assert_eq!(q("$.store.book[?(@.price < 10)].title"), ["\"A\""]);
        assert_eq!(q("$.store.book[?(@.price >= 12.99)].title"), ["\"B\"", "\"C \\\"q\\\"\""]);
        assert_eq!(q("$.store.book[?(@.title == 'C \"q\"')].price"), ["22"]);
        assert_eq!(q("$.store.book[?(@.isbn)].title"), ["\"A\""]);
        assert_eq!(q("$.store.book[?(@.stock == null)].price"), ["22"]);
        assert_eq!(q("$.store.book[?(@.ok == true)].price"), ["22"]);
        assert_eq!(q("$.store.book[?@.title != 'A'].title").len(), 2);
        assert_eq!(q("$..[?(@.price > 15)].price"), ["22", "19.95"]);
    }

    #[test]
    fn errors_are_explained() {
        let doc = Document::parse(DOC.as_bytes());
        for bad in ["store", "$.", "$[", "$.a[?(x)]", "$['a", "$.a b"] {
            assert!(json_path(&doc, bad, 10).is_err(), "{bad}");
        }
        assert!(json_path(&doc, "$[", 10).unwrap_err().contains("position"));
    }

    #[test]
    fn string_values() {
        let escaped = ["\"a", "n", "\"b", "\" ", "u00e9 ", "ud83d", "ude80\""].join("\\");
        assert_eq!(string_value(escaped.as_bytes()), "a\n\"b\" \u{e9} \u{1f680}");
        assert_eq!(string_value(b"\"plain\""), "plain");
        let bad = ["\"bad ", "u12\""].join("\\");
        assert_eq!(string_value(bad.as_bytes()), ["bad ", "u12"].join("\\"));
    }

    #[test]
    fn text_search() {
        let doc = Document::parse(DOC.as_bytes());
        let keys = find_text(&doc, "price", false, 10);
        assert_eq!(keys.total, 4);
        assert!(keys.hits.iter().all(|h| h.in_key));
        let values = find_text(&doc, "ZOË", true, 10);
        assert_eq!(values.total, 0, "only ASCII letters ignore case");
        assert_eq!(find_text(&doc, "ZO", true, 10).total, 1);
        assert!(!find_text(&doc, "Zo", false, 10).hits[0].in_key);
        // Limit applies to hits, not to the count.
        let limited = find_text(&doc, "t", false, 2);
        assert_eq!(limited.hits.len(), 2);
        assert!(limited.total > 2);
        assert_eq!(find_text(&doc, "", false, 10).total, 0);
        // Structure characters between members are not hits.
        assert_eq!(find_text(&doc, "{", false, 10).total, 0);
    }
}
