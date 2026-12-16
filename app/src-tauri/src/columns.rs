//! UTF-16 offsets are used only by CodeMirror. Native tree/preview offsets
//! already count bytes, even when a whole document occupies a single line.
use super::*;

const STEP: usize = 4096;

#[derive(Default)]
pub(super) struct Columns {
    lines: std::sync::Mutex<HashMap<usize, Vec<(usize, usize)>>>,
}

impl Columns {
    fn before(&self, line: usize, bytes: &[u8], offset: usize, utf16: bool) -> (usize, usize) {
        if offset < STEP || bytes.len() < STEP {
            return (0, 0);
        }
        let Ok(mut lines) = self.lines.lock() else {
            return (0, 0);
        };
        let points = lines.entry(line).or_insert_with(|| {
            let Ok(text) = std::str::from_utf8(bytes) else {
                return vec![];
            };
            let mut points = Vec::with_capacity(bytes.len() / STEP);
            let mut start = 0;
            let mut units = 0;
            while start + STEP < bytes.len() {
                let mut end = start + STEP;
                while !text.is_char_boundary(end) {
                    end += 1;
                }
                units += text[start..end].encode_utf16().count();
                points.push((end, units));
                start = end;
            }
            points
        });
        let i = points.partition_point(|&(b, u)| (if utf16 { u } else { b }) <= offset);
        if i == 0 {
            (0, 0)
        } else {
            points[i - 1]
        }
    }
}

impl Open {
    pub(super) fn column16(&self, line: usize, byte_col: u32) -> usize {
        let bytes = self.line_bytes(line);
        let end = (byte_col as usize).min(bytes.len());
        let (start, units) = self.columns.before(line, bytes, end, false);
        units
            + String::from_utf8_lossy(&bytes[start..end])
                .encode_utf16()
                .count()
    }

    pub(super) fn byte_offset(&self, line: usize, column: usize) -> u32 {
        let start = self.lines.range(line, 1).start;
        let bytes = self.line_bytes(line);
        if !self.editable || column == 0 {
            return (start + column.min(bytes.len())) as u32;
        }
        let (mut offset, mut units) = self.columns.before(line, bytes, column, true);
        // Up to three UTF-8 bytes per UTF-16 unit, plus a partial scalar.
        let end = offset
            .saturating_add((column - units).saturating_mul(3))
            .saturating_add(3)
            .min(bytes.len());
        for c in String::from_utf8_lossy(&bytes[offset..end]).chars() {
            if units >= column {
                break;
            }
            units += c.len_utf16();
            offset += c.len_utf8();
        }
        (start + offset.min(bytes.len())) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_line_crosses_block_boundaries_without_splitting_unicode() {
        let line = format!("{}🍏{}東京", "a".repeat(STEP - 1), "ż🌙".repeat(9000));
        let input = format!("0\n{line}");
        let open = Open::new(input.as_bytes().to_vec(), true);
        let native = Open::new(input.as_bytes().to_vec(), false);
        for (byte, _) in line.char_indices().step_by(101).chain([(line.len(), ' ')]) {
            let units = line[..byte].encode_utf16().count();
            assert_eq!(open.column16(1, byte as u32), units);
            assert_eq!(open.byte_offset(1, units), 2 + byte as u32);
            assert_eq!(native.byte_offset(1, byte), 2 + byte as u32);
        }
        assert_eq!(open.byte_offset(1, STEP), (2 + STEP - 1 + 4) as u32);
        assert_eq!(native.byte_offset(1, usize::MAX), input.len() as u32);
        assert!(native.columns.lines.lock().unwrap().is_empty());
    }
}
