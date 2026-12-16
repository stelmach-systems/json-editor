use super::*;
use std::path::{Path, PathBuf};

pub async fn snapshot(
    bytes: Vec<u8>,
    dialect: Dialect,
    state: &AppState,
) -> Result<Opened, String> {
    if bytes.len() > jsoncore::MAX_LEN {
        return Err("File too large".into());
    }
    let open =
        tauri::async_runtime::spawn_blocking(move || Arc::new(Open::parse(bytes, false, dialect)))
            .await
            .map_err(|e| e.to_string())?;
    let id = state.insert(open.clone(), Meta::default())?;
    Ok(opened(id, &open, &Meta::default(), 0.0))
}

fn git_file(path: &Path, operation: &[&str]) -> Result<Vec<u8>, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("gitUnavailable")?;
    // Git interprets ./ relative to the file's directory. No shell, index writes or checkout.
    let output = std::process::Command::new("/usr/bin/git")
        .current_dir(path.parent().ok_or("gitUnavailable")?)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(operation)
        .arg(format!("HEAD:./{name}"))
        .output()
        .map_err(|_| "gitUnavailable")?;
    if !output.status.success() {
        return Err("gitUnavailable".into());
    }
    Ok(output.stdout)
}

fn git_head(path: &Path) -> Result<Vec<u8>, String> {
    git_file(path, &["cat-file", "blob"])
}

type GitRanges = Option<(String, Vec<(usize, usize)>)>;

#[tauri::command]
pub async fn git_ranges(
    doc: DocId,
    revision: u32,
    known: Option<String>,
    state: State<'_, AppState>,
) -> Result<GitRanges, String> {
    let path = state.meta(doc)?.path.ok_or("gitUnavailable")?;
    let current = state.get(doc)?;
    if current.revision != revision {
        return Err("treeBusy".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&path);
        let id = String::from_utf8(git_file(path, &["rev-parse", "--verify"])?)
            .map_err(|_| "gitUnavailable")?;
        if known.as_ref() == Some(&id) {
            return Ok(None);
        }
        let original = git_head(path)?;
        if original.len() > 1_000_000_000 {
            return Err("tooLarge".into());
        }
        // No structural index is needed to draw the line gutter.
        let left = String::from_utf8_lossy(&original);
        let right = String::from_utf8_lossy(current.doc.src());
        let normalize = |s: &str| s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let a = normalize(&left);
        let b = normalize(&right);
        let diff = similar::TextDiff::configure()
            .timeout(std::time::Duration::from_secs(2))
            .diff_lines(&a, &b);
        let ranges = diff
            .ops()
            .iter()
            .filter(|op| op.tag() != similar::DiffTag::Equal)
            .map(|op| {
                let new = op.new_range();
                (new.start, new.end.max(new.start + 1))
            })
            .collect();
        Ok(Some((id, ranges)))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_git(doc: DocId, state: State<'_, AppState>) -> Result<Opened, String> {
    let path = state.meta(doc)?.path.ok_or("gitUnavailable")?;
    let data = tauri::async_runtime::spawn_blocking(move || git_head(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())??;
    snapshot(data, state.get(doc)?.doc.dialect, &state).await
}

#[tauri::command]
pub async fn open_disk(doc: DocId, state: State<'_, AppState>) -> Result<Opened, String> {
    let path = state.meta(doc)?.path.ok_or("invalidTarget")?;
    let data = tauri::async_runtime::spawn_blocking(move || {
        if std::fs::metadata(&path)?.len() > 1_000_000_000 {
            return Err(std::io::Error::other("tooLarge"));
        }
        std::fs::read(path)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    snapshot(data, state.get(doc)?.doc.dialect, &state).await
}

#[tauri::command]
pub fn merge_text(doc: DocId, revision: u32, state: State<'_, AppState>) -> Result<String, String> {
    let source = state.get(doc)?;
    if source.revision != revision || source.doc.src().len() > MAX_EDITABLE_BYTES {
        return Err("mergeConflict".into());
    }
    Ok(std::str::from_utf8(source.doc.src())
        .map_err(|e| e.to_string())?
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n"))
}

fn snapshot_bytes(open: &Open) -> Result<&[u8], String> {
    if open.tree_editable {
        return Err("Not a snapshot".into());
    }
    std::str::from_utf8(open.doc.src()).map_err(|e| e.to_string())?;
    Ok(open.doc.src())
}

#[tauri::command]
pub fn snapshot_text(doc: DocId, state: State<'_, AppState>) -> Result<String, String> {
    let open = state.get(doc)?;
    let bytes = snapshot_bytes(&open)?;
    if bytes.len() > MAX_EDITABLE_BYTES {
        return Err("Snapshot too large for CodeMirror".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    Ok(text.trim_start_matches('\u{feff}').replace("\r\n", "\n"))
}

// Large files keep their exact bytes (including BOM and line endings) in Rust.
// A compare-and-swap prevents a delayed edit from replacing a newer document.
#[tauri::command]
pub async fn change_large(
    doc: DocId,
    revision: u32,
    op: Option<tree_edit::TreeOp>,
    snapshot: Option<DocId>,
    direction: Option<undo::Direction>,
    state: State<'_, AppState>,
) -> Result<DocInfo, String> {
    let old = state.get(doc)?;
    if old.revision != revision || !old.tree_editable {
        return Err("treeBusy".into());
    }
    let source = snapshot.map(|id| state.get(id)).transpose()?;
    let start = Instant::now();
    let next = tauri::async_runtime::spawn_blocking(move || {
        let next = match (op, source, direction) {
            (None, Some(source), None) => {
                let mut next =
                    Open::parse(snapshot_bytes(&source)?.to_vec(), false, old.doc.dialect);
                next.tree_editable = true;
                next
            }
            (op, None, direction) => undo::change(&old, op, direction)?,
            _ => return Err("invalidTarget".to_string()),
        };
        Ok(Arc::new(next))
    })
    .await
    .map_err(|e| e.to_string())??;
    let meta = {
        let mut docs = state.docs.write().map_err(poisoned)?;
        let entry = docs.get_mut(&doc).ok_or("Document closed")?;
        if entry.open.revision != revision {
            return Err("treeBusy".into());
        }
        entry.open = next.clone();
        entry.meta.clone()
    };
    Ok(doc_info(
        doc,
        &next,
        &meta,
        start.elapsed().as_secs_f64() * 1000.0,
    ))
}

pub fn draft_path(app: &tauri::AppHandle, key: &str) -> Result<PathBuf, String> {
    if key.is_empty() || !key.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
        return Err("Invalid draft".into());
    }
    Ok(session_path(app)?.with_file_name(format!("draft-{key}.json")))
}

// Write each large revision once. Publish the new session before retiring old drafts.
pub fn persist(app: &tauri::AppHandle, data: &str, state: &AppState) -> Result<(), String> {
    static LAUNCH: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let launch = LAUNCH.get_or_init(|| millis(std::time::SystemTime::now()));
    let file = session_path(app)?;
    let mut session: serde_json::Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
    let mut keep = Vec::new();
    for tab in session["tabs"].as_array_mut().ok_or("Invalid session")? {
        if let Some(id) = tab
            .as_object_mut()
            .and_then(|o| o.remove("draftId"))
            .and_then(|v| v.as_u64())
        {
            let meta = state.meta(id as DocId)?;
            tab["baseline"] = meta.baseline.into();
            if let Some(text) = tab["text"].as_str() {
                let raw =
                    String::from_utf8(meta.endings.encode(text)).map_err(|e| e.to_string())?;
                tab["text"] = raw.into();
            }
        }
        if let Some(id) = tab["large"].as_u64() {
            let open = state.get(id as DocId)?;
            let key = format!("{launch}-{}", open.revision);
            let path = draft_path(app, &key)?;
            if !path.exists() {
                write_atomic(&path, open.doc.src()).map_err(|e| e.to_string())?;
            }
            keep.push(path);
            tab["draft"] = key.into();
            tab.as_object_mut().unwrap().remove("large");
        }
    }
    let previous = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    write_atomic(
        &file,
        &serde_json::to_vec(&session).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if let Some(tabs) = previous.as_ref().and_then(|s| s["tabs"].as_array()) {
        for key in tabs.iter().filter_map(|tab| tab["draft"].as_str()) {
            let path = draft_path(app, key)?;
            if !keep.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_edit_preserves_bom_crlf_duplicates_and_number_spelling() {
        let mut bytes = b"\xef\xbb\xbf{\r\n\"x\":1.000, \"x\":2\r\n}".to_vec();
        bytes.resize(MAX_EDITABLE_BYTES + 2, b' ');
        let mut open = Open::new(bytes.clone(), false);
        open.tree_editable = true;
        let out = undo::change(
            &open,
            Some(tree_edit::TreeOp::SetValue {
                node: 2,
                text: "3".into(),
            }),
            None,
        )
        .unwrap();
        let pos = bytes.iter().position(|&b| b == b'2').unwrap();
        bytes[pos] = b'3';
        assert_eq!(out.doc.src(), bytes);
        let reverted = undo::change(&out, None, Some(undo::Direction::Undo)).unwrap();
        assert_eq!(reverted.doc.src(), open.doc.src());
    }
}
