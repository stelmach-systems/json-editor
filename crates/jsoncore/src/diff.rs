//! Structural comparison of two documents.
//!
//! Compares meaning, not text: whitespace, key order and the way a value is
//! written (`1.0` against `1`, an escape against the character it stands for)
//! are not differences. Array elements are aligned, so one inserted element
//! is reported as one addition rather than as a change to everything after it.

use crate::{string_value, Document, Kind, NodeId};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

/// One difference. `a` is the element in the first document, `b` in the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub a: Option<NodeId>,
    pub b: Option<NodeId>,
    /// For an unmatched member, (parent, next sibling) on the opposite side.
    pub insertion: Option<(NodeId, Option<NodeId>)>,
}

#[derive(Debug, Default)]
pub struct Diff {
    /// The first `limit` differences, in document order.
    pub changes: Vec<Change>,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
}

impl Diff {
    pub fn total(&self) -> usize {
        self.added + self.removed + self.changed
    }
}

/// Arrays whose differing middle parts multiply to more than this are
/// compared position by position instead of being aligned.
const MAX_ALIGN_CELLS: usize = 4_000_000;

/// Nesting deeper than this is reported as one change instead of being
/// descended into, to bound stack use.
const MAX_DEPTH: usize = 400;

fn hash_of(value: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

// The decimal point position can exceed any fixed-width integer. Keep the
// common case allocation-free and adjust exceptionally long exponents in
// decimal, in linear time even for a token with millions of exponent digits.
#[derive(PartialEq, Eq, Hash)]
enum Position {
    Small(i64),
    Large(bool, Vec<u8>),
}

impl Position {
    fn new(raw: &[u8], shift: i64) -> Self {
        let negative = raw.first() == Some(&b'-');
        let raw = raw.strip_prefix(b"-").or_else(|| raw.strip_prefix(b"+")).unwrap_or(raw);
        let raw = &raw[raw.iter().take_while(|&&d| d == b'0').count()..];
        const LIMIT: i64 = 1_000_000_000_000_000_000;
        if raw.len() <= 18 {
            let n = raw.iter().fold(0i64, |n, d| n * 10 + i64::from(d - b'0'));
            let pos = shift + if negative { -n } else { n };
            if pos.abs() < LIMIT {
                return Self::Small(pos);
            }
            return Self::Large(negative, pos.abs().to_string().into_bytes());
        }
        // |shift| is bounded by the document size, so the sign cannot flip.
        let mut digits = raw.to_vec();
        let mut carry = if negative { -shift } else { shift };
        for d in digits.iter_mut().rev() {
            if carry == 0 { break; }
            carry += i64::from(*d - b'0');
            *d = b'0' + carry.rem_euclid(10) as u8;
            carry = carry.div_euclid(10);
        }
        if carry > 0 { digits.insert(0, b'1'); }
        if digits[0] == b'0' {
            digits.remove(0);
            if digits.len() <= 18 {
                let n = digits.iter().fold(0i64, |n, d| n * 10 + i64::from(d - b'0'));
                return Self::Small(if negative { -n } else { n });
            }
        }
        Self::Large(negative, digits)
    }

    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use Position::*;
        match (self, other) {
            (Small(a), Small(b)) => a.cmp(b),
            (Large(false, _), Small(_)) | (Small(_), Large(true, _)) => std::cmp::Ordering::Greater,
            (Small(_), Large(false, _)) | (Large(true, _), Small(_)) => std::cmp::Ordering::Less,
            (Large(sa, a), Large(sb, b)) => sb.cmp(sa).then_with(|| {
                let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
                if *sa { order.reverse() } else { order }
            }),
        }
    }
}

/// Sign, significant digits and decimal point position relative to the first digit.
fn number_key(text: &[u8]) -> (bool, Vec<u8>, Position) {
    let mut i = 0;
    let negative = text.first() == Some(&b'-');
    if matches!(text.first(), Some(b'-' | b'+')) {
        i = 1;
    }
    match &text[i..] {
        b"NaN" | b"Infinity" => return (negative, text[i..].to_vec(), Position::Small(0)),
        [b'0', b'x' | b'X', hex @ ..] => {
            if let Some(n) = std::str::from_utf8(hex)
                .ok()
                .and_then(|s| u128::from_str_radix(s, 16).ok())
            {
                let (_, digits, exp) = number_key(n.to_string().as_bytes());
                return (negative && n != 0, digits, exp);
            }
            // Never round a large integer to compare it.
            return (negative, text[i..].to_ascii_lowercase(), Position::Small(0));
        }
        _ => {}
    }
    let mut digits = Vec::new();
    let mut exponent: i64 = 0;
    let mut written = &[][..];
    let mut in_fraction = false;
    while i < text.len() {
        match text[i] {
            d @ b'0'..=b'9' => {
                digits.push(d);
                if in_fraction {
                    exponent -= 1;
                }
            }
            b'.' => in_fraction = true,
            b'e' | b'E' => {
                written = &text[i + 1..];
                break;
            }
            _ => break,
        }
        i += 1;
    }
    let lead = digits.iter().take_while(|&&d| d == b'0').count();
    digits.drain(..lead);
    while digits.last() == Some(&b'0') {
        digits.pop();
        exponent = exponent.saturating_add(1);
    }
    if digits.is_empty() {
        return (false, digits, Position::Small(0));
    }
    let position = Position::new(written, exponent + digits.len() as i64);
    (negative, digits, position)
}

/// Compare decimal source tokens without rounding large identifiers through f64.
pub fn compare_numbers(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let (na, da, ea) = number_key(a);
    let (nb, db, eb) = number_key(b);
    if da.iter().chain(&db).any(|b| !b.is_ascii_digit()) {
        return crate::number_value(a).unwrap_or_default()
            .total_cmp(&crate::number_value(b).unwrap_or_default());
    }
    let magnitude = da.is_empty().cmp(&db.is_empty()).reverse()
        .then_with(|| ea.cmp(&eb))
        .then_with(|| da.cmp(&db));
    nb.cmp(&na).then(if na { magnitude.reverse() } else { magnitude })
}

/// One hash per node such that equal hashes mean equal values.
fn hashes(doc: &Document) -> Option<Vec<u64>> {
    let mut names = HashSet::new();
    let count = doc.nodes.len();
    let mut out = vec![0u64; count];
    // Children have larger ids than their parent, so going backwards every
    // child is hashed before the container that holds it.
    for id in (0..count as NodeId).rev() {
        let node = doc.node(id);
        out[id as usize] = match node.kind {
            Kind::Object => {
                // Summed, so the order of members does not matter.
                if names.capacity() > 4096 { names = HashSet::new(); }
                names.clear();
                let mut sum = 0u64;
                for child in doc.children(id) {
                    let key = doc.key(child).map(string_value).unwrap_or_default();
                    sum = sum.wrapping_add(hash_of((key.as_ref(), out[child as usize])));
                    if !names.insert(key) { return None; }
                }
                hash_of((0u8, sum))
            }
            Kind::Array => {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                1u8.hash(&mut h);
                for child in doc.children(id) {
                    out[child as usize].hash(&mut h);
                }
                h.finish()
            }
            Kind::String => hash_of((2u8, string_value(doc.text(id)).as_ref())),
            Kind::Number => hash_of((3u8, number_key(doc.text(id)))),
            Kind::True => hash_of(4u8),
            Kind::False => hash_of(5u8),
            Kind::Null => hash_of(6u8),
            Kind::Invalid => hash_of((7u8, doc.text(id))),
        };
    }
    Some(out)
}

struct Run<'d> {
    a: &'d Document,
    b: &'d Document,
    ha: Vec<u64>,
    hb: Vec<u64>,
    offset: usize,
    limit: usize,
    out: Diff,
}

impl Run<'_> {
    fn push(&mut self, kind: ChangeKind, a: Option<NodeId>, b: Option<NodeId>) {
        match kind {
            ChangeKind::Added => self.out.added += 1,
            ChangeKind::Removed => self.out.removed += 1,
            ChangeKind::Changed => self.out.changed += 1,
        }
        if self.out.total() > self.offset && self.out.changes.len() < self.limit {
            self.out.changes.push(Change { kind, a, b, insertion: None });
        }
    }

    fn same(&self, a: NodeId, b: NodeId) -> bool {
        self.ha[a as usize] == self.hb[b as usize]
    }

    fn missing(&mut self, kind: ChangeKind, child: NodeId, parent: NodeId, before: Option<NodeId>) {
        let n = self.out.changes.len();
        self.push(kind, (kind == ChangeKind::Removed).then_some(child), (kind == ChangeKind::Added).then_some(child));
        if let Some(change) = self.out.changes.get_mut(n) {
            change.insertion = Some((parent, before));
        }
    }

    fn pair(&mut self, a: NodeId, b: NodeId, depth: usize) {
        if self.same(a, b) {
            return;
        }
        match (self.a.node(a).kind, self.b.node(b).kind) {
            (Kind::Object, Kind::Object) if depth < MAX_DEPTH => self.objects(a, b, depth),
            (Kind::Array, Kind::Array) if depth < MAX_DEPTH => self.arrays(a, b, depth),
            _ => self.push(ChangeKind::Changed, Some(a), Some(b)),
        }
    }

    fn objects(&mut self, a: NodeId, b: NodeId, depth: usize) {
        let mut in_b: HashMap<String, (NodeId, bool)> = HashMap::new();
        for child in self.b.children(b) {
            let key = self.b.key(child).map(string_value).unwrap_or_default().into_owned();
            in_b.entry(key).or_insert((child, false));
        }
        let mut seen_a: HashMap<String, ()> = HashMap::new();
        for child in self.a.children(a) {
            let key = self.a.key(child).map(string_value).unwrap_or_default().into_owned();
            if seen_a.insert(key.clone(), ()).is_some() {
                continue;
            }
            match in_b.get_mut(&key) {
                Some((other, used)) => {
                    *used = true;
                    let other = *other;
                    self.pair(child, other, depth + 1);
                }
                None => self.missing(ChangeKind::Removed, child, b, None),
            }
        }
        for child in self.b.children(b) {
            let key = self.b.key(child).map(string_value).unwrap_or_default();
            if in_b.get(key.as_ref()) == Some(&(child, false)) {
                self.missing(ChangeKind::Added, child, a, None);
            }
        }
    }

    fn arrays(&mut self, a: NodeId, b: NodeId, depth: usize) {
        let xs: Vec<NodeId> = self.a.children(a).collect();
        let ys: Vec<NodeId> = self.b.children(b).collect();
        let mut head = 0;
        while head < xs.len() && head < ys.len() && self.same(xs[head], ys[head]) {
            head += 1;
        }
        let mut tail = 0;
        while tail < xs.len() - head && tail < ys.len() - head && self.same(xs[xs.len() - 1 - tail], ys[ys.len() - 1 - tail]) {
            tail += 1;
        }
        let ends = (xs.get(xs.len() - tail).copied(), ys.get(ys.len() - tail).copied());
        let xs = &xs[head..xs.len() - tail];
        let ys = &ys[head..ys.len() - tail];
        if xs.is_empty() || ys.is_empty() || xs.len().saturating_mul(ys.len()) > MAX_ALIGN_CELLS {
            self.gap(xs, ys, depth, (a,b), ends);
            return;
        }
        // Longest common subsequence over element hashes; the elements on it
        // are unchanged and everything between them is a gap to report.
        let (n, m) = (xs.len(), ys.len());
        let width = m + 1;
        let mut table = vec![0u32; (n + 1) * width];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                table[i * width + j] = if self.same(xs[i], ys[j]) {
                    table[(i + 1) * width + j + 1] + 1
                } else {
                    table[(i + 1) * width + j].max(table[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        let (mut gap_i, mut gap_j) = (0, 0);
        while i < n && j < m {
            if self.same(xs[i], ys[j]) {
                self.gap(&xs[gap_i..i], &ys[gap_j..j], depth, (a,b), (Some(xs[i]), Some(ys[j])));
                i += 1;
                j += 1;
                gap_i = i;
                gap_j = j;
            } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
        self.gap(&xs[gap_i..], &ys[gap_j..], depth, (a,b), ends);
    }

    /// Elements between two unchanged ones: paired in order while both sides
    /// have some, the rest removed or added.
    fn gap(&mut self, xs: &[NodeId], ys: &[NodeId], depth: usize, parents: (NodeId, NodeId), next: (Option<NodeId>, Option<NodeId>)) {
        let both = xs.len().min(ys.len());
        for k in 0..both {
            self.pair(xs[k], ys[k], depth + 1);
        }
        for &x in &xs[both..] {
            self.missing(ChangeKind::Removed, x, parents.1, next.1);
        }
        for &y in &ys[both..] {
            self.missing(ChangeKind::Added, y, parents.0, next.0);
        }
    }
}

/// Differences that turn `a` into `b`. At most `limit` are listed; the
/// counters cover all of them.
pub fn diff(a: &Document, b: &Document, limit: usize) -> Diff {
    diff_page(a,b,0,limit)
}

/// Return a bounded page without allocating the changes on earlier pages.
pub fn diff_page(a: &Document, b: &Document, offset: usize, limit: usize) -> Diff {
    if a.src() == b.src() && a.dialect == b.dialect { return Diff::default(); }
    // A partial tree or ambiguous names cannot establish source equality.
    // The app provides a line diff here. Other callers get one opaque change.
    let opaque = || {
        let mut out = Diff { changed: 1, ..Diff::default() };
        if offset == 0 && limit > 0 {
            out.changes.push(Change { kind: ChangeKind::Changed, a: a.root(), b: b.root(), insertion: None });
        }
        out
    };
    if !a.is_valid() || !b.is_valid() { return opaque(); }
    let Some(ha) = hashes(a) else { return opaque() };
    let Some(hb) = hashes(b) else { return opaque() };
    let mut run = Run { a, b, ha, hb, offset, limit, out: Diff::default() };
    match (a.root(), b.root()) {
        (Some(x), Some(y)) => run.pair(x, y, 0),
        (Some(x), None) => run.push(ChangeKind::Removed, Some(x), None),
        (None, Some(y)) => run.push(ChangeKind::Added, None, Some(y)),
        (None, None) => {}
    }
    run.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: &str, b: &str) -> Vec<(ChangeKind, String, String)> {
        let (da, db) = (Document::parse(a), Document::parse(b));
        diff(&da, &db, 100)
            .changes
            .iter()
            .map(|c| {
                let text = |d: &Document, id: Option<NodeId>| id.map(|i| String::from_utf8_lossy(d.text(i)).into_owned()).unwrap_or_default();
                (c.kind, text(&da, c.a), text(&db, c.b))
            })
            .collect()
    }

    #[test]
    fn formatting_key_order_and_notation_are_not_differences() {
        assert!(run(r#"{"a": 1, "b": [1.0, "x"]}"#, "{\n  \"b\": [1, \"x\"],\n  \"a\": 1e0\n}").is_empty());
        assert!(run("[100, 0.0, -0]", "[1e2, 0, 0]").is_empty());
    }

    #[test]
    fn big_integers_are_compared_exactly() {
        let changes = run("[9000000000000000001]", "[9000000000000000002]");
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, ChangeKind::Changed);
    }

    #[test]
    fn members_are_matched_by_key() {
        let changes = run(r#"{"a": 1, "b": 2, "c": {"d": true}}"#, r#"{"c": {"d": false}, "a": 1, "e": null}"#);
        assert_eq!(
            changes,
            vec![
                (ChangeKind::Removed, "2".into(), "".into()),
                (ChangeKind::Changed, "true".into(), "false".into()),
                (ChangeKind::Added, "".into(), "null".into()),
            ]
        );
    }

    #[test]
    fn an_inserted_element_is_one_addition() {
        let changes = run("[1, 2, 3, 4]", "[1, 2, 99, 3, 4]");
        assert_eq!(changes, vec![(ChangeKind::Added, "".into(), "99".into())]);
        let changes = run(r#"[{"id": 1}, {"id": 2}, {"id": 3}]"#, r#"[{"id": 2}, {"id": 3}]"#);
        assert_eq!(changes, vec![(ChangeKind::Removed, r#"{"id": 1}"#.into(), "".into())]);
    }

    #[test]
    fn a_changed_element_is_descended_into() {
        let changes = run(r#"[{"id": 1, "n": "a"}, {"id": 2}]"#, r#"[{"id": 1, "n": "b"}, {"id": 2}]"#);
        assert_eq!(changes, vec![(ChangeKind::Changed, "\"a\"".into(), "\"b\"".into())]);
    }

    #[test]
    fn later_page_keeps_totals_and_insertion_points() {
        let a = Document::parse("[1,4]");
        let b = Document::parse("[1,2,3,4]");
        let page = diff_page(&a, &b, 1, 1);
        assert_eq!(page.total(), 2);
        assert_eq!(page.changes.len(), 1);
        assert_eq!(page.changes[0].b, Some(3));
        assert_eq!(page.changes[0].insertion, Some((0,Some(2))));
    }

    #[test]
    fn counts_cover_changes_past_the_limit() {
        let (a, b) = (Document::parse("[1,2,3,4,5]"), Document::parse("[6,7,8,9,10]"));
        let d = diff(&a, &b, 2);
        assert_eq!(d.changes.len(), 2);
        assert_eq!(d.changed, 5);
        assert_eq!(d.total(), 5);
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let depth = 50_000;
        let a = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        let b = format!("{}2{}", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(diff(&Document::parse(a), &Document::parse(b), 10).total(), 1);
    }

    #[test]
    fn incomplete_trees_never_hide_trailing_input() {
        let a = Document::parse(r#"{"a":1}"#);
        let b = Document::parse(r#"{"a":1} {"x":2}"#);
        assert_eq!(diff(&a, &b, 1).total(), 1);
        assert_eq!(diff(&b, &b, 1).total(), 0);
    }

    #[test]
    fn repeated_names_cannot_cancel_out_in_a_parent_hash() {
        let a = Document::parse(r#"[{"id":1,"id":2}]"#);
        for b in [r#"[{"id":2,"id":1}]"#, r#"[{"id":1,"\u0069d":3}]"#] {
            assert_eq!(diff(&a, &Document::parse(b), 1).total(), 1);
        }
    }

    #[test]
    fn exponents_beyond_machine_range_compare_exactly() {
        let a = Document::parse("1e10000000000000000001");
        let b = Document::parse("1e10000000000000000002");
        assert_eq!(diff(&a, &b, 2).total(), 1);
        assert!(compare_numbers(b"1e-99999999999999999999", b"1e-99999999999999999998").is_lt());
        assert_eq!(compare_numbers(b"1e10000000000000000000000000000000000000000",
                                   b"10e9999999999999999999999999999999999999999"), std::cmp::Ordering::Equal);
        let d = Document::parse("[1e9223372036854775808,2]");
        assert_eq!(crate::json_path(&d, "$[?(@ > 2)]", 10).unwrap(), [1]);
    }
}
