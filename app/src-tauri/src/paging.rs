use super::*;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
const PAGE: u64 = 65536;
const LIMIT: u64 = 1_000_000_000;

pub fn load(path: &Path, app: &tauri::AppHandle) -> Result<Vec<u8>, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    if size > LIMIT {
        return Err("paged".into());
    }
    load_exact(&mut f, size as usize, |percent| {
        let _ = app.emit("file-progress", (path, percent));
    })
}

// Do not grow a full-size allocation to probe for EOF. A changing file
// must not be presented as a successfully loaded, possibly truncated draft.
fn load_exact(
    reader: &mut impl Read,
    len: usize,
    mut progress: impl FnMut(usize),
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| "paged")?;
    let mut last = 0;
    while bytes.len() < len {
        let end = (bytes.len() + 4 * 1024 * 1024).min(len);
        let mut chunk = reader.take((end - bytes.len()) as u64);
        chunk.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() != end {
            return Err("fileChanged".into());
        }
        if len > MAX_EDITABLE_BYTES {
            let percent = (end * 100 / len).max(1);
            if percent != last {
                progress(percent);
                last = percent;
            }
        }
    }
    if reader.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
        return Err("fileChanged".into());
    }
    Ok(bytes)
}

// Move each boundary to the next UTF-8 lead byte. No overlap or lost characters.
fn page(path: &Path, index: u64) -> std::io::Result<(u64, u64, String)> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let start = index.saturating_mul(PAGE).min(len);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    f.take(PAGE + 3).read_to_end(&mut buf)?;
    let adjust = |mut i: usize| {
        while buf.get(i).is_some_and(|b| b & 0xc0 == 0x80) && i % (PAGE as usize) < 3 {
            i += 1;
        }
        i.min(buf.len())
    };
    let from = if start == 0 { 0 } else { adjust(0) };
    let to = adjust(PAGE as usize);
    Ok((
        len,
        start + from as u64,
        String::from_utf8_lossy(&buf[from..to]).into_owned(),
    ))
}

#[tauri::command]
pub async fn file_page(path: String, index: u64) -> Result<(u64, u64, String), String> {
    tauri::async_runtime::spawn_blocking(move || page(Path::new(&path), index))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_load_rejects_growth_and_truncation_and_reports_progress() {
        for size in [2, 4] {
            assert_eq!(
                load_exact(&mut &b"123"[..], size, |_| {}).unwrap_err(),
                "fileChanged"
            );
        }
        let bytes = vec![b'a'; MAX_EDITABLE_BYTES + 11];
        let mut progress = vec![];
        let loaded = load_exact(&mut bytes.as_slice(), bytes.len(), |p| progress.push(p)).unwrap();
        assert_eq!(loaded, bytes);
        assert!(progress.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(progress.last(), Some(&100));
        assert_eq!(load_exact(&mut &b""[..], 0, |_| {}).unwrap(), b"");
    }

    #[test]
    fn reads_last_page_of_sparse_file_over_one_gb() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("json-sparse-{}", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        let offset = PAGE * 16384;
        file.seek(SeekFrom::Start(offset)).unwrap();
        file.write_all("koniec 🍏".as_bytes()).unwrap();
        let (size, from, text) = page(&path, offset / PAGE).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(size > LIMIT);
        assert_eq!(from, offset);
        assert_eq!(text, "koniec 🍏");
    }

    #[test]
    fn page_boundaries() {
        let path = std::env::temp_dir().join(format!("json-paging-{}", std::process::id()));
        let raw = "a".repeat(PAGE as usize - 1) + "🍏ż";
        std::fs::write(&path, &raw).unwrap();
        assert_eq!(page(&path, 0).unwrap().2 + &page(&path, 1).unwrap().2, raw);
        std::fs::remove_file(path).unwrap();
    }
}
