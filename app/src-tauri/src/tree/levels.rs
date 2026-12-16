//! Depth presets traverse a predictable subset of preorder. Save the cursor
//! every 512 rows, then replay at most one block before a requested page.
use super::*;

const STEP: usize = 512;
const LEVELS: usize = 12;

#[derive(Clone, Copy, Default)]
struct Frame {
    parent: NodeId,
    index: u32,
}

#[derive(Clone, Copy, Default)]
struct Cursor {
    id: NodeId,
    depth: usize,
    ancestors: [Frame; LEVELS],
}

impl Cursor {
    fn advance(&mut self, doc: &Document, level: usize) -> bool {
        let node = doc.node(self.id);
        let expanded = self.depth < level && node.next > self.id + 1;
        if expanded {
            self.ancestors[self.depth] = Frame {
                parent: self.id,
                index: 0,
            };
            self.depth += 1;
            self.id += 1;
        } else {
            self.id = node.next;
            while self.depth > 0 {
                let frame = &mut self.ancestors[self.depth - 1];
                if self.id < doc.node(frame.parent).next {
                    frame.index += 1;
                    break;
                }
                self.depth -= 1;
            }
        }
        expanded
    }

    fn item(&mut self, open: &Open, level: usize) -> Item {
        let doc = &open.doc;
        let mut key = 0;
        let mut index = None;
        for frame in &self.ancestors[..self.depth] {
            key = branch_key(doc, frame.parent, key, index.unwrap_or(0));
            index = Some(frame.index);
        }
        let id = self.id;
        let depth = self.depth as u32;
        key = branch_key(doc, id, key, index.unwrap_or(0));
        Item {
            row: make_row(open, id, index.map(|i| i as usize)),
            key: key.to_string(),
            depth,
            expanded: self.advance(doc, level),
            matched: false,
        }
    }
}

pub(super) struct Levels {
    level: usize,
    pub total: usize,
    blocks: Vec<Cursor>,
}

impl Levels {
    pub fn build(doc: &Document, level: usize) -> Option<Self> {
        if level > LEVELS {
            return None;
        }
        let mut cursor = Cursor::default();
        let mut index = Self {
            level,
            total: 0,
            blocks: Vec::new(),
        };
        while (cursor.id as usize) < doc.nodes.len() {
            if index.total.is_multiple_of(STEP) {
                index.blocks.push(cursor);
            }
            cursor.advance(doc, level);
            index.total += 1;
        }
        Some(index)
    }

    pub fn locate(&self, doc: &Document, id: NodeId) -> Option<usize> {
        let block = self.blocks.partition_point(|c| c.id <= id).checked_sub(1)?;
        let mut cursor = self.blocks[block];
        let mut row = block * STEP;
        while row < self.total && cursor.id < id {
            cursor.advance(doc, self.level);
            row += 1;
        }
        (row < self.total && cursor.id == id).then_some(row)
    }

    pub fn rows(&self, open: &Open, first: usize, limit: usize) -> Vec<Item> {
        if first >= self.total {
            return Vec::new();
        }
        let mut cursor = self.blocks[first / STEP];
        for _ in 0..first % STEP {
            cursor.advance(&open.doc, self.level);
        }
        let count = (self.total - first).min(limit).min(MAX_ROWS_PER_CALL);
        (0..count).map(|_| cursor.item(open, self.level)).collect()
    }

    #[cfg(test)]
    pub fn capacity_bytes(&self) -> usize {
        self.blocks.capacity() * std::mem::size_of::<Cursor>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_matches_explicit_branches_including_partial_last_page() {
        let text = format!(
            r#"[{}null]"#,
            r#"{"a":[1,2,{"x":0}],"b":true},"#.repeat(1350)
        );
        let open = Open::new(text.into_bytes(), false);
        for depth in [0, 1, 2, 3, 4, 12] {
            let levels = Levels::build(&open.doc, depth).unwrap();
            let explicit = Projection::build(
                &open.doc,
                View {
                    expanded: vec![format!("@{depth}"), "!123".into()],
                    filter: String::new(),
                },
                None,
            );
            assert_eq!(levels.total, explicit.positions.len());
            for first in [
                0,
                1,
                499,
                511,
                512,
                513,
                1024,
                levels.total - 1,
                levels.total,
                usize::MAX,
            ] {
                let rows = levels.rows(&open, first, 36);
                let reference = explicit.rows(&open, first, 36);
                assert_eq!(
                    serde_json::to_value(&rows).unwrap(),
                    serde_json::to_value(reference).unwrap()
                );
                for (i, item) in rows.iter().enumerate() {
                    assert_eq!(levels.locate(&open.doc, item.row.id), Some(first + i));
                }
            }
            assert!(levels.locate(&open.doc, u32::MAX).is_none());
        }
    }
}
