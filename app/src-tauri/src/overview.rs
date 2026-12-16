use super::*;
use std::io::{BufRead, BufReader};
use std::path::Path;

// Only long lines need entries. Each entry holds the cumulative continuation count.
pub fn wraps(src: &[u8], lines: &LineIndex) -> Vec<(usize, usize)> {
    let mut extra = 0;
    let mut result = vec![];
    for line in 0..lines.line_count() {
        let bytes = &src[lines.range(line, 1)];
        if bytes.len() > MAX_LINE_BYTES {
            let len = bytes.strip_suffix(b"\n").unwrap_or(bytes);
            let len = len.strip_suffix(b"\r").unwrap_or(len).len();
            extra += (len - 1) / WRAP_BYTES;
            result.push((line, extra));
        }
    }
    result
}

pub fn row_count(open: &Open) -> usize {
    open.lines.line_count() + open.wraps.last().map_or(0, |w| w.1)
}

pub fn row_bytes(open: &Open, row: usize) -> &[u8] {
    let i = open
        .wraps
        .partition_point(|(line, extra)| line + extra < row);
    let prior = if i == 0 { 0 } else { open.wraps[i - 1].1 };
    let line = open
        .wraps
        .get(i)
        .map_or(row - prior, |w| w.0.min(row - prior));
    let bytes = open.line_bytes(line);
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    if open.wraps.get(i).is_none_or(|w| w.0 != line) {
        return bytes;
    }
    let mut start = (row - prior - line) * WRAP_BYTES;
    let mut end = (start + WRAP_BYTES).min(bytes.len());
    while start > 0 && bytes.get(start).is_some_and(|b| b & 0xc0 == 0x80) {
        start -= 1
    }
    while end > start && bytes.get(end).is_some_and(|b| b & 0xc0 == 0x80) {
        end -= 1
    }
    &bytes[start..end]
}

// A bounded raster of the whole document. No source strings cross IPC.
fn raster(open: &Open) -> Vec<Vec<u8>> {
    let count = row_count(open);
    let height = count.min(900);
    (0..height)
        .map(|row| {
            let line = row * count / height;
            let src = row_bytes(open, line);
            let mut pixels = Vec::with_capacity(96);
            let mut quoted = false;
            let mut escaped = false;
            for &b in src.iter().take(96) {
                if b == b'\n' || b == b'\r' {
                    break;
                }
                if b == b'"' && !escaped {
                    quoted = !quoted;
                }
                escaped = b == b'\\' && !escaped;
                pixels.push(match b {
                    b' ' | b'\t' => 0,
                    b'"' => 2,
                    _ if quoted => 2,
                    b'0'..=b'9' | b'-' => 3,
                    b'{' | b'}' | b'[' | b']' | b':' | b',' => 1,
                    _ => 4,
                });
            }
            pixels
        })
        .collect()
}

#[tauri::command]
pub fn miniature(
    doc: DocId,
    revision: u32,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<u8>>, String> {
    let open = state.get(doc)?;
    if open.revision != revision {
        return Err("treeBusy".into());
    }
    Ok(raster(&open))
}

#[derive(Serialize)]
pub struct RepairPage {
    count: usize,
    rows: Vec<(usize, usize, String, String, String, String)>,
}
#[tauri::command]
pub async fn preview_repairs(
    doc: DocId,
    revision: u32,
    offset: usize,
    state: State<'_, AppState>,
) -> Result<RepairPage, String> {
    let open = state.get(doc)?;
    if open.revision != revision || !open.tree_editable || open.editable {
        return Err("treeBusy".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let edits = jsoncore::repair_edits(&open.doc);
        let src = open.doc.src();
        let rows = edits
            .iter()
            .enumerate()
            .skip(offset)
            .take(100)
            .map(|(i, e)| {
                let (line, col) = open.lines.line_col(e.start as u32);
                // Keep neighbouring repairs out of this edit's context.
                let previous = if i == 0 { 0 } else { edits[i - 1].end };
                let next = edits.get(i + 1).map_or(src.len(), |edit| edit.start);
                let mut from = previous.max(e.start.saturating_sub(40));
                let mut to = next.min(e.end + 40);
                while from < e.start && src[from] & 0xc0 == 0x80 {
                    from += 1;
                }
                while to > e.end && src.get(to).is_some_and(|b| b & 0xc0 == 0x80) {
                    to -= 1;
                }
                (
                    line,
                    col as usize,
                    clip(&src[from..e.start], 40),
                    clip(&src[e.start..e.end], 200),
                    clip(&e.text, 200),
                    clip(&src[e.end..to], 40),
                )
            })
            .collect();
        RepairPage {
            count: edits.len(),
            rows,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

// Count changed line positions in huge files without loading even a whole minified line.
fn line_at(reader: &mut impl BufRead) -> std::io::Result<Option<[u8; 32]>> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let mut seen = false;
    loop {
        let bytes = reader.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        seen = true;
        let end = bytes.iter().position(|&b| b == b'\n');
        let n = end.map_or(bytes.len(), |i| i + 1);
        hasher.update(&bytes[..n]);
        reader.consume(n);
        if end.is_some() {
            break;
        }
    }
    Ok(seen.then(|| hasher.finalize().into()))
}

fn positional(a: impl std::io::Read, b: impl std::io::Read) -> std::io::Result<usize> {
    let mut left = BufReader::new(a);
    let mut right = BufReader::new(b);
    let mut count = 0;
    loop {
        let x = line_at(&mut left)?;
        let y = line_at(&mut right)?;
        if x.is_none() && y.is_none() {
            return Ok(count);
        }
        count += usize::from(x != y);
    }
}

fn delta(root: &Path, file: &Path, older: u64, newer: u64) -> Result<(usize, bool), String> {
    let path = |at| history::version_path(root, file, at);
    let a = path(older);
    let b = path(newer);
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX);
    let mode = modes::for_path(file.to_string_lossy().as_ref());
    if !mode.source_only() && size(&a).saturating_add(size(&b)) <= 64 * 1024 * 1024 {
        let load = |path: &Path| {
            std::fs::read(path)
                .map(|bytes| Document::parse_as(bytes, mode))
                .map_err(|e| e.to_string())
        };
        let left = load(&a)?;
        let right = load(&b)?;
        if left.is_valid() && right.is_valid()
            && diagnostics::duplicates(&left).count == 0 && diagnostics::duplicates(&right).count == 0
        {
            let d = jsoncore::diff(&left, &right, 0);
            return Ok((d.added + d.removed + d.changed, false));
        }
    }
    let open = |p| std::fs::File::open(p).map_err(|e| e.to_string());
    positional(open(a)?, open(b)?)
        .map(|n| (n, true))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn version_delta(
    app: tauri::AppHandle,
    path: String,
    older: u64,
    newer: u64,
) -> Result<(usize, bool), String> {
    let root = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || delta(&root, Path::new(&path), older, newer))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn huge_line_and_missing_tail() {
        let a = "x".repeat(80_000) + "\n";
        let b = a.clone() + "\n";
        assert_eq!(positional(a.as_bytes(), b.as_bytes()).unwrap(), 1);
        assert_eq!(positional(&b"x\nx\n"[..], &b"x\ny\n"[..]).unwrap(), 1);
    }
    #[test]
    fn virtual_rows_cover_long_unicode_lines_exactly() {
        let original = format!(
            "start\r\n{}🍏{}\nend\n{}",
            "x".repeat(159),
            "ż".repeat(2400),
            "a".repeat(4300)
        );
        let doc = Open::new(original.as_bytes().to_vec(), false);
        let all: Vec<u8> = (0..row_count(&doc))
            .flat_map(|i| {
                let row = row_bytes(&doc, i);
                assert!(std::str::from_utf8(row).is_ok());
                row.to_vec()
            })
            .collect();
        assert_eq!(all, original.replace(['\n', '\r'], "").as_bytes());
    }

    #[test]
    fn history_uses_structure_then_falls_back_to_lines() {
        let root = std::env::temp_dir().join(format!("json-editor-delta-{}", std::process::id()));
        for name in ["data.json", "data.yaml"] {
            let path = Path::new(name);
            history::record(&root, path, br#"{"x":1,"y":2}"#, 1).unwrap();
            history::record(&root, path, br#"{"y":2, "x":1}"#, 2).unwrap();
            history::record(&root, path, b"{\n", 3).unwrap();
            let expected = if name.ends_with("yaml") {
                (1, true)
            } else {
                (0, false)
            };
            assert_eq!(delta(&root, path, 1, 2).unwrap(), expected);
            assert_eq!(delta(&root, path, 2, 3).unwrap(), (1, true));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bounded_preview() {
        let doc = Open::new(" [1]\n".repeat(2000).into_bytes(), true);
        let rows = raster(&doc);
        assert_eq!(rows.len(), 900);
        assert_eq!(rows[0], [0, 1, 3, 1]);
    }
}
