//! Lossless, error-tolerant JSON index.
//!
//! The document model is the source text itself. Parsing never builds values:
//! it produces a flat, pre-order array of [`Node`]s that only record *where*
//! each key and value sits in the text. Edits made through the tree can then
//! replace exactly the bytes of one node and leave the rest of the file
//! untouched (key order, number spelling, whitespace, duplicate keys).
//!
//! The parser never fails. Problems are collected as [`Diagnostic`]s and
//! parsing continues, so a broken document still gets a usable tree.

use memchr::{memchr, memchr2, memchr2_iter};

mod dialect;
mod diff;
mod extended;
mod format;
mod query;
mod repair;

pub use dialect::{number_value, Dialect};
pub use diff::{compare_numbers, diff, diff_page, Change, ChangeKind, Diff};
pub use format::{detect_indent, format, format_limited, Style};
pub use query::{find_in, find_text, json_path, json_path_checked, string_value, SearchField, TextHit, TextSearch};
pub use repair::{repair, repair_edits, Repaired};

/// Index of a node in [`Document::nodes`].
pub type NodeId = u32;

/// Marker for "no key" / "no parent".
pub const NONE: u32 = u32::MAX;

/// Largest document the 32-bit offsets can address.
pub const MAX_LEN: usize = u32::MAX as usize - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Object,
    Array,
    String,
    Number,
    True,
    False,
    Null,
    /// Text that is not a JSON value (kept so the tree still covers it).
    Invalid,
}

/// One key/value position. 24 bytes; nodes are stored in document order.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Node {
    /// Byte offset of the first byte of the value.
    pub start: u32,
    /// Byte offset one past the last byte of the value.
    pub end: u32,
    /// Byte offset of the key token (object members only), else [`NONE`].
    pub key_start: u32,
    /// Index of the next node that is not a descendant of this one.
    /// Children of a container are `id + 1`, then each child's `next`.
    pub next: NodeId,
    pub parent: NodeId,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    TrailingComma,
    MissingComma,
    MissingColon,
    MissingValue,
    SingleQuotedString,
    UnquotedKey,
    Comment,
    UnterminatedString,
    UnterminatedComment,
    UnclosedContainer,
    MismatchedClose,
    InvalidEscape,
    InvalidUnicodeEscape,
    UnescapedControl,
    InvalidUtf8,
    InvalidNumber,
    InvalidLiteral,
    UnexpectedCharacter,
    ContentAfterRoot,
    EmptyDocument,
    EmptyRecord,
    UnexpectedBom,
}

impl Problem {
    /// Whether an automatic repair can fix this without guessing at data.
    pub fn repairable(self) -> bool {
        !matches!(
            self,
            Problem::InvalidEscape
                | Problem::InvalidUnicodeEscape
                | Problem::InvalidUtf8
                | Problem::UnexpectedCharacter
                | Problem::ContentAfterRoot
                | Problem::EmptyDocument
                | Problem::EmptyRecord
                | Problem::UnexpectedBom
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Diagnostic {
    pub offset: u32,
    pub problem: Problem,
}

/// A source buffer together with its parsed index.
pub struct Document {
    pub dialect: Dialect,
    pub comments: Vec<std::ops::Range<usize>>,
    src: Vec<u8>,
    pub nodes: Vec<Node>,
    pub diagnostics: Vec<Diagnostic>,
}

struct Frame {
    node: NodeId,
    is_object: bool,
    /// A value was just read: the next token must be `,` or a close.
    after_value: bool,
    /// A `,` was just read: a close here is a trailing comma.
    after_comma: bool,
}

struct Parser<'a> {
    dialect: Dialect,
    comments: Vec<std::ops::Range<usize>>,
    src: &'a [u8],
    i: usize,
    nodes: Vec<Node>,
    diags: Vec<Diagnostic>,
    stack: Vec<Frame>,
}

/// Maximum number of diagnostics kept; a binary file must not exhaust memory.
const MAX_DIAGNOSTICS: usize = 10_000;

impl<'a> Parser<'a> {
    fn report(&mut self, offset: usize, problem: Problem) {
        if self.dialect.comments() && matches!(problem, Problem::Comment | Problem::TrailingComma) {
            return;
        }
        if self.dialect == Dialect::Json5 && problem == Problem::SingleQuotedString {
            return;
        }
        if self.diags.len() < MAX_DIAGNOSTICS {
            self.diags.push(Diagnostic { offset: offset as u32, problem });
        }
    }

    fn skip_trivia(&mut self) {
        let s = self.src;
        loop {
            while self.i < s.len() && matches!(s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
                self.i += 1;
            }
            if self.dialect == Dialect::Json5 {
                let size = dialect::whitespace(&s[self.i..]);
                if size > 0 {
                    self.i += size;
                    continue;
                }
            }
            if self.i + 1 < s.len() && s[self.i] == b'/' {
                let at = self.i;
                match s[self.i + 1] {
                    b'/' => {
                        self.report(at, Problem::Comment);
                        self.i = at + 2;
                        while self.i < s.len() && !matches!(s[self.i], b'\r' | b'\n') {
                            if self.dialect == Dialect::Json5
                                && matches!(&s[self.i..], [0xe2, 0x80, 0xa8 | 0xa9, ..])
                            {
                                break;
                            }
                            self.i += 1;
                        }
                        if self.dialect.comments() {
                            self.comments.push(at..self.i);
                        }
                        continue;
                    }
                    b'*' => {
                        self.report(at, Problem::Comment);
                        match memchr::memmem::find(&s[at + 2..], b"*/") {
                            Some(n) => self.i = at + 2 + n + 2,
                            None => {
                                self.report(at, Problem::UnterminatedComment);
                                self.i = s.len();
                            }
                        }
                        if self.dialect.comments() {
                            self.comments.push(at..self.i);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            return;
        }
    }

    /// Offset just past the last non-whitespace byte before the cursor.
    fn after_previous_token(&self) -> usize {
        let mut j = self.i.min(self.src.len());
        while j > 0 && matches!(self.src[j - 1], b' ' | b'\n' | b'\r' | b'\t') {
            j -= 1;
        }
        j
    }

    /// Scans a quoted string starting at `self.i`; returns its end offset.
    fn scan_string(&mut self, quote: u8) -> usize {
        let s = self.src;
        let start = self.i;
        let mut j = start + 1;
        while j < s.len() {
            match s[j] {
                c if c == quote => return j + 1,
                b'\\' => {
                    match s.get(j + 1) {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {}
                        Some(b'\'') if quote == b'\'' => {}
                        Some(b'u') => {
                            if s.get(j + 2..j + 6).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)) {
                                j += 4;
                            } else {
                                self.report(j, Problem::InvalidUnicodeEscape);
                            }
                        }
                        Some(b'x') if self.dialect == Dialect::Json5 => {
                            if s.get(j + 2..j + 4)
                                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
                            {
                                j += 2;
                            } else {
                                self.report(j, Problem::InvalidEscape);
                            }
                        }
                        Some(b'0')
                            if self.dialect == Dialect::Json5
                                && !s.get(j + 2).is_some_and(u8::is_ascii_digit) => {}
                        Some(c) if self.dialect == Dialect::Json5 && !c.is_ascii_digit() => {
                            if *c == b'\r' && s.get(j + 2) == Some(&b'\n') {
                                j += 1;
                            }
                        }
                        _ => self.report(j, Problem::InvalidEscape),
                    }
                    j += 1;
                }
                0..=0x1f if self.dialect != Dialect::Json5 || matches!(s[j], b'\r' | b'\n') => {
                    self.report(j, Problem::UnescapedControl)
                }
                _ => {}
            }
            j += 1;
        }
        self.report(start, Problem::UnterminatedString);
        s.len()
    }

    /// End of a run of bytes that cannot be a delimiter (numbers, words).
    fn scan_bare(&self) -> usize {
        let s = self.src;
        let mut j = self.i;
        while j < s.len()
            && !(self.dialect == Dialect::Json5 && dialect::whitespace(&s[j..]) > 0)
            && !(s[j] == b'/' && matches!(s.get(j + 1), Some(b'/' | b'*')))
            && !matches!(
                s[j],
                b',' | b':' | b']' | b'}' | b'[' | b'{' | b'"' | b' ' | b'\n' | b'\r' | b'\t'
            )
        {
            j += 1;
        }
        j
    }

    fn push(&mut self, kind: Kind, start: usize, end: usize, key_start: u32) -> NodeId {
        let id = self.nodes.len() as NodeId;
        let parent = self.stack.last().map_or(NONE, |f| f.node);
        self.nodes.push(Node {
            start: start as u32,
            end: end as u32,
            key_start,
            next: id + 1,
            parent,
            kind,
        });
        id
    }

    fn value_done(&mut self) {
        if let Some(f) = self.stack.last_mut() {
            f.after_value = true;
            f.after_comma = false;
        }
    }

    fn close_top(&mut self, end: usize) {
        if let Some(f) = self.stack.pop() {
            let len = self.nodes.len() as NodeId;
            let n = &mut self.nodes[f.node as usize];
            n.end = end as u32;
            n.next = len;
        }
        self.value_done();
    }

    fn parse_value(&mut self, key_start: u32) {
        let s = self.src;
        let at = self.i;
        if at >= s.len() {
            self.report(at, Problem::MissingValue);
            return;
        }
        match s[at] {
            b'{' | b'[' => {
                let is_object = s[at] == b'{';
                let kind = if is_object { Kind::Object } else { Kind::Array };
                let node = self.push(kind, at, at + 1, key_start);
                self.stack.push(Frame { node, is_object, after_value: false, after_comma: false });
                self.i = at + 1;
            }
            b'"' | b'\'' => {
                if s[at] == b'\'' {
                    self.report(at, Problem::SingleQuotedString);
                }
                let end = self.scan_string(s[at]);
                self.push(Kind::String, at, end, key_start);
                self.i = end;
                self.value_done();
            }
            b',' | b':' | b']' | b'}' => {
                // A value was expected but a delimiter came: leave it for the
                // caller so structure is preserved.
                self.report(at, Problem::MissingValue);
                self.value_done();
            }
            _ => {
                let end = self.scan_bare().max(at + 1);
                let text = &s[at..end];
                let kind = match text {
                    b"true" => Kind::True,
                    b"false" => Kind::False,
                    b"null" => Kind::Null,
                    _ if self.dialect == Dialect::Json5 && dialect::number(text) => Kind::Number,
                    _ if matches!(text[0], b'-' | b'+' | b'.' | b'0'..=b'9')
                        && text.iter().any(u8::is_ascii_digit) =>
                    {
                        if !is_json_number(text) {
                            self.report(at, Problem::InvalidNumber);
                        }
                        Kind::Number
                    }
                    b"True" | b"TRUE" => {
                        self.report(at, Problem::InvalidLiteral);
                        Kind::True
                    }
                    b"False" | b"FALSE" => {
                        self.report(at, Problem::InvalidLiteral);
                        Kind::False
                    }
                    b"None" | b"nil" | b"NULL" | b"undefined" => {
                        self.report(at, Problem::InvalidLiteral);
                        Kind::Null
                    }
                    _ => {
                        self.report(at, Problem::UnexpectedCharacter);
                        Kind::Invalid
                    }
                };
                self.push(kind, at, end, key_start);
                self.i = end;
                self.value_done();
            }
        }
    }

    /// Reads `key :` inside an object and returns the key's offset.
    fn parse_key(&mut self) -> u32 {
        let s = self.src;
        let at = self.i;
        match s[at] {
            b'"' => self.i = self.scan_string(b'"'),
            b'\'' => {
                self.report(at, Problem::SingleQuotedString);
                self.i = self.scan_string(b'\'');
            }
            _ => {
                self.i = self.scan_bare().max(at + 1);
                if self.dialect != Dialect::Json5 || !dialect::identifier(&s[at..self.i]) {
                    self.report(at, Problem::UnquotedKey);
                }
            }
        }
        self.skip_trivia();
        if self.i < s.len() && s[self.i] == b':' {
            self.i += 1;
        } else {
            let at = self.after_previous_token();
            self.report(at, Problem::MissingColon);
        }
        self.skip_trivia();
        at as u32
    }

    // A virtual array gives JSONPath and the table a single root. Limit the
    // parser to one line at a time so a broken string cannot consume the next.
    fn records(&mut self) {
        let all = self.src;
        if self.i != 0 {
            self.report(0, Problem::UnexpectedBom);
        }
        self.push(Kind::Array, self.i, all.len(), NONE);
        while self.i < all.len() {
            let start = self.i;
            let end = memchr(b'\n', &all[start..]).map_or(all.len(), |n| start + n);
            self.src = &all[..end];
            let first = self.nodes.len();
            self.run();
            for node in &mut self.nodes[first..] {
                if node.parent == NONE {
                    node.parent = 0;
                }
            }
            self.i = end + 1;
        }
        self.src = all;
        self.nodes[0].next = self.nodes.len() as NodeId;
    }

    fn run(&mut self) {
        let start = self.i;
        let s = self.src;
        let mut root_done = false;
        loop {
            self.skip_trivia();
            let eof = self.i >= s.len();
            let Some(top) = self.stack.last() else {
                if eof {
                    if !root_done {
                        if self.dialect == Dialect::Jsonl {
                            self.report(start, Problem::EmptyRecord);
                        } else {
                            self.report(0, Problem::EmptyDocument);
                        }
                    }
                    return;
                }
                if root_done {
                    // Stray closers and extra values after the root are kept
                    // as nodes so nothing in the file is invisible.
                    self.report(self.i, Problem::ContentAfterRoot);
                    if matches!(s[self.i], b']' | b'}' | b',' | b':') {
                        self.i += 1;
                        continue;
                    }
                }
                self.parse_value(NONE);
                if self.stack.is_empty() && !root_done {
                    // parse_value on a delimiter consumes nothing.
                    if self.nodes.is_empty() {
                        self.i += 1;
                        continue;
                    }
                }
                root_done = true;
                continue;
            };
            let (is_object, after_value, after_comma) =
                (top.is_object, top.after_value, top.after_comma);
            if eof {
                if after_comma {
                    self.report(s.len(), Problem::TrailingComma);
                    self.stack.last_mut().unwrap().after_comma = false;
                    continue;
                }
                let open = self.nodes[top.node as usize].start as usize;
                self.report(open, Problem::UnclosedContainer);
                self.close_top(s.len());
                continue;
            }
            let c = s[self.i];
            if c == b'}' || c == b']' {
                if after_comma {
                    self.report(self.i, Problem::TrailingComma);
                }
                if (c == b'}') != is_object {
                    self.report(self.i, Problem::MismatchedClose);
                }
                self.i += 1;
                self.close_top(self.i);
                continue;
            }
            if after_value {
                if c == b',' {
                    self.i += 1;
                } else {
                    // Point at the end of the previous value, where the
                    // comma belongs, not at the start of the next line.
                    let at = self.after_previous_token();
                    self.report(at, Problem::MissingComma);
                }
                let f = self.stack.last_mut().unwrap();
                f.after_value = false;
                f.after_comma = c == b',';
                continue;
            }
            if c == b',' {
                // `[1,,2]` or `[,1]`: an empty slot.
                self.report(self.i, Problem::MissingValue);
                self.i += 1;
                continue;
            }
            if is_object {
                if c == b':' {
                    self.report(self.i, Problem::UnexpectedCharacter);
                    self.i += 1;
                    continue;
                }
                let key = self.parse_key();
                self.parse_value(key);
            } else {
                if c == b':' {
                    self.report(self.i, Problem::UnexpectedCharacter);
                    self.i += 1;
                    continue;
                }
                self.parse_value(NONE);
            }
        }
    }
}

/// Strict RFC 8259 number grammar.
pub fn is_json_number(t: &[u8]) -> bool {
    let mut i = 0;
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < t.len() && t[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > s
    };
    if i < t.len() && t[i] == b'-' {
        i += 1;
    }
    if i < t.len() && t[i] == b'0' {
        i += 1;
    } else if !digits(&mut i) {
        return false;
    }
    if i < t.len() && t[i] == b'.' {
        i += 1;
        if !digits(&mut i) {
            return false;
        }
    }
    if i < t.len() && (t[i] == b'e' || t[i] == b'E') {
        i += 1;
        if i < t.len() && (t[i] == b'+' || t[i] == b'-') {
            i += 1;
        }
        if !digits(&mut i) {
            return false;
        }
    }
    i == t.len()
}

impl Document {
    /// Indexes `src`. Never fails; see [`Document::diagnostics`].
    ///
    /// # Panics
    /// If `src` is longer than [`MAX_LEN`].
    pub fn parse(src: impl Into<Vec<u8>>) -> Self {
        Self::parse_as(src, Dialect::Json)
    }

    pub fn parse_as(src: impl Into<Vec<u8>>, dialect: Dialect) -> Self {
        let owned: Vec<u8> = src.into();
        assert!(owned.len() <= MAX_LEN, "document larger than 4 GiB");
        if dialect.source_only() {
            return Self { src: owned, dialect, nodes: vec![], comments: vec![], diagnostics: vec![] };
        }
        let src: &[u8] = &owned;
        // Skip a UTF-8 byte order mark; offsets stay relative to `src`.
        let i = if src.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 };
        let mut p = Parser {
            dialect,
            comments: Vec::new(),
            src,
            i,
            // Typical JSON has roughly one node per 10-20 bytes.
            nodes: Vec::with_capacity(src.len() / 16 + 16),
            diags: Vec::new(),
            stack: Vec::with_capacity(64),
        };
        if let Err(e) = std::str::from_utf8(src) {
            p.report(e.valid_up_to(), Problem::InvalidUtf8);
        }
        if dialect == Dialect::Jsonl {
            p.records();
        } else {
            p.run();
        }
        p.nodes.shrink_to_fit();
        let (nodes, diagnostics) = (p.nodes, p.diags);
        let comments = p.comments;
        Document {
            src: owned,
            nodes,
            diagnostics,
            dialect,
            comments,
        }
    }

    /// The document text, byte for byte as it was given.
    pub fn src(&self) -> &[u8] {
        &self.src
    }

    pub fn is_valid(&self) -> bool {
        !self.dialect.source_only() && self.diagnostics.is_empty()
    }

    pub fn root(&self) -> Option<NodeId> {
        (!self.nodes.is_empty()).then_some(0)
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    /// Source text of a value, byte for byte.
    pub fn text(&self, id: NodeId) -> &[u8] {
        let n = self.node(id);
        &self.src[n.start as usize..n.end as usize]
    }

    /// Source text of a member's key including its quotes, if it has one.
    pub fn key(&self, id: NodeId) -> Option<&[u8]> {
        let n = self.node(id);
        if n.key_start == NONE {
            return None;
        }
        let s = n.key_start as usize;
        let src = &self.src[..];
        let end = match src[s] {
            q @ (b'"' | b'\'') => {
                let mut j = s + 1;
                loop {
                    match memchr2(q, b'\\', &src[j..n.start as usize]) {
                        Some(k) if src[j + k] == b'\\' => j = (j + k + 2).min(n.start as usize),
                        Some(k) => break j + k + 1,
                        None => break n.start as usize,
                    }
                }
            }
            _ => {
                let mut j = s;
                while j < n.start as usize
                    && src[j] != b'/'
                    && dialect::whitespace(&src[j..]) == 0
                    && !matches!(src[j], b':' | b' ' | b'\n' | b'\r' | b'\t')
                {
                    j += 1;
                }
                j
            }
        };
        Some(&src[s..end])
    }

    /// Direct children of a container, in document order.
    pub fn children(&self, id: NodeId) -> Children<'_> {
        let n = self.node(id);
        let (cur, end) = match n.kind {
            Kind::Object | Kind::Array => (id + 1, n.next),
            _ => (0, 0),
        };
        Children { doc: self, cur, end }
    }

    /// Deepest node whose value or key covers `offset` (cursor -> tree sync).
    pub fn node_at(&self, offset: u32) -> Option<NodeId> {
        // Nodes are sorted by start; find the last one starting at or before
        // the offset, then walk up until one actually contains it.
        let idx = self.nodes.partition_point(|n| n.key_or_start() <= offset);
        let mut id = idx.checked_sub(1)? as NodeId;
        loop {
            let n = self.node(id);
            if offset < n.end {
                return Some(id);
            }
            if n.parent == NONE {
                return None;
            }
            id = n.parent;
        }
    }

    /// Ancestors from the root down to `id` (breadcrumb / path bar).
    pub fn path(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut cur = id;
        while cur != NONE {
            out.push(cur);
            cur = self.node(cur).parent;
        }
        out.reverse();
        out
    }

    /// Position of `id` among its siblings (array index). O(siblings).
    pub fn index_in_parent(&self, id: NodeId) -> Option<usize> {
        let parent = self.node(id).parent;
        if parent == NONE {
            return None;
        }
        self.children(parent).position(|c| c == id)
    }

    /// Bytes held by the node index.
    pub fn index_bytes(&self) -> usize {
        self.nodes.len() * std::mem::size_of::<Node>()
    }
}

impl Node {
    fn key_or_start(&self) -> u32 {
        if self.key_start == NONE { self.start } else { self.key_start }
    }
}

pub struct Children<'d> {
    doc: &'d Document,
    cur: NodeId,
    end: NodeId,
}

impl Iterator for Children<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        if self.cur >= self.end {
            return None;
        }
        let id = self.cur;
        self.cur = self.doc.node(id).next;
        Some(id)
    }
}

/// Offsets of line starts, for line/column display and viewport slicing.
pub struct LineIndex {
    starts: Vec<u32>,
    len: u32,
}

impl LineIndex {
    pub fn new(src: &[u8]) -> Self {
        let mut starts = vec![0u32];
        starts.extend(memchr2_iter(b'\r', b'\n', src)
            .filter(|&i| src[i] == b'\n' || src.get(i + 1) != Some(&b'\n'))
            .map(|i| i as u32 + 1));
        LineIndex { starts, len: src.len() as u32 }
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Zero-based (line, byte column) of an offset.
    pub fn line_col(&self, offset: u32) -> (usize, u32) {
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        (line, offset - self.starts[line])
    }

    /// Byte range covering `count` lines starting at `first`.
    pub fn range(&self, first: usize, count: usize) -> std::ops::Range<usize> {
        let a = self.starts.get(first).copied().unwrap_or(self.len);
        let b = self.starts.get(first + count).copied().unwrap_or(self.len);
        a as usize..b as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(src: &str) -> Vec<Problem> {
        Document::parse(src.as_bytes()).diagnostics.iter().map(|d| d.problem).collect()
    }

    #[test]
    fn valid_document_has_no_diagnostics() {
        let src = r#"{"a": [1, 2.50, -3e10, true, false, null], "b": {"c": "x\"y"}, "a": 9123372036854000123}"#;
        let d = Document::parse(src.as_bytes());
        assert!(d.is_valid(), "{:?}", d.diagnostics);
        let kids: Vec<_> = d.children(0).collect();
        assert_eq!(kids.len(), 3);
        assert_eq!(d.key(kids[0]), Some(&b"\"a\""[..]));
        // Number spelling and duplicate keys survive untouched.
        assert_eq!(d.text(kids[2]), b"9123372036854000123");
        assert_eq!(d.key(kids[2]), Some(&b"\"a\""[..]));
        let arr: Vec<_> = d.children(kids[0]).map(|c| d.text(c)).collect();
        assert_eq!(arr[1], b"2.50");
        assert_eq!(d.text(0), src.as_bytes());
    }

    #[test]
    fn scalars_and_empty_containers() {
        for src in ["1", "\"x\"", "null", "[]", "{}", " [ ] ", "[[],{}]"] {
            assert!(Document::parse(src.as_bytes()).is_valid(), "{src}");
        }
        assert_eq!(problems(""), [Problem::EmptyDocument]);
        assert_eq!(problems("  \n"), [Problem::EmptyDocument]);
    }

    #[test]
    fn recovers_from_common_mistakes() {
        assert_eq!(problems("[1, 2,]"), [Problem::TrailingComma]);
        assert_eq!(problems("{\"a\": 1 \"b\": 2}"), [Problem::MissingComma]);
        assert_eq!(problems("{\"a\" 1}"), [Problem::MissingColon]);
        assert_eq!(problems("{a: 1}"), [Problem::UnquotedKey]);
        assert_eq!(problems("{'a': 'b'}"), [Problem::SingleQuotedString, Problem::SingleQuotedString]);
        assert_eq!(problems("[True, None]"), [Problem::InvalidLiteral, Problem::InvalidLiteral]);
        assert_eq!(problems("[01, 1., .5]").len(), 3);
        assert_eq!(problems("// c\n[1 /* x */]"), [Problem::Comment, Problem::Comment]);
        assert_eq!(problems("[1, 2"), [Problem::UnclosedContainer]);
        assert_eq!(problems("{\"a\": [1, 2}"), [Problem::MismatchedClose, Problem::UnclosedContainer]);
        assert_eq!(problems("[1,,2]"), [Problem::MissingValue]);
        assert_eq!(problems("{\"a\":}"), [Problem::MissingValue]);
        assert_eq!(problems("\"abc"), [Problem::UnterminatedString]);
        assert_eq!(problems("[1] [2]"), [Problem::ContentAfterRoot]);
    }

    #[test]
    fn tree_survives_errors() {
        let d = Document::parse(b"{\"a\": 1 \"b\": [1, 2,], c: 3}");
        let keys: Vec<_> = d.children(0).map(|c| d.key(c).unwrap()).collect();
        assert_eq!(keys, [&b"\"a\""[..], b"\"b\"", b"c"]);
    }

    #[test]
    fn never_hangs_or_panics_on_garbage() {
        let samples: [&[u8]; 10] = [
            b"}", b"]]]", b":", b",", b"{:}", b"{,}", b"[:]", b"\xff\xfe\x00", b"{\"a\"", b"/*",
        ];
        for s in samples {
            let _ = Document::parse(s);
        }
        // Every prefix of a document must parse without panicking.
        let src = br#"{"k": [1, {"x": "y\n", 'q': tru}, // c
            -1.5e+3], "z": nul}"#;
        for n in 0..=src.len() {
            let _ = Document::parse(&src[..n]);
        }
    }

    #[test]
    fn deep_nesting_does_not_overflow_the_stack() {
        let depth = 200_000;
        let mut s = "[".repeat(depth);
        s.push_str(&"]".repeat(depth));
        let d = Document::parse(s.as_bytes());
        assert!(d.is_valid());
        assert_eq!(d.nodes.len(), depth);
        assert_eq!(d.path(depth as u32 - 1).len(), depth);
    }

    #[test]
    fn node_at_and_path() {
        let src = br#"{"users": [{"name": "Ala"}, {"name": "Ola"}]}"#;
        let d = Document::parse(src);
        let off = memchr::memmem::find(src, b"Ola").unwrap() as u32;
        let id = d.node_at(off).unwrap();
        assert_eq!(d.text(id), b"\"Ola\"");
        let path = d.path(id);
        assert_eq!(path.len(), 4);
        assert_eq!(d.key(path[1]), Some(&b"\"users\""[..]));
        assert_eq!(d.index_in_parent(path[2]), Some(1));
        // On a key, the member that owns the key is reported.
        let koff = memchr::memmem::find(src, b"users").unwrap() as u32;
        assert_eq!(d.node_at(koff), Some(path[1]));
    }

    #[test]
    fn string_grammar_applies_to_keys_and_values() {
        assert!(problems(r#"{"\"\\\/\b\f\n\r\t":"\u0000\u00fF\uD83D\uDE80🐾"}"#).is_empty());
        assert_eq!(problems(r#"{"\q":"\u12g4","x":"\u0"}"#),
            [Problem::InvalidEscape, Problem::InvalidUnicodeEscape, Problem::InvalidUnicodeEscape]);
        for byte in 0..32 {
            let d = Document::parse(vec![b'"', byte, b'"']);
            assert_eq!(d.diagnostics[0].problem, Problem::UnescapedControl);
            assert_eq!(d.diagnostics[0].offset, 1);
        }
        assert_eq!(Document::parse(vec![b'"', 255, b'"']).diagnostics[0].problem, Problem::InvalidUtf8);
        assert!(Document::parse("{\"key\\").key(0).is_none());
    }

    #[test]
    fn bom_and_unicode() {
        let src = "\u{feff}{\"miasto\": \"Łódź 東京 🚀\"}";
        let d = Document::parse(src.as_bytes());
        assert!(d.is_valid());
        let v = d.children(0).next().unwrap();
        assert_eq!(std::str::from_utf8(d.text(v)).unwrap(), "\"Łódź 東京 🚀\"");
    }

    #[test]
    fn line_index() {
        let li = LineIndex::new(b"ab\ncd\n\nef");
        assert_eq!(li.line_count(), 4);
        assert_eq!(li.line_col(4), (1, 1));
        assert_eq!(li.range(1, 2), 3..7);
        assert_eq!(li.range(3, 5), 7..9);
    }
}
