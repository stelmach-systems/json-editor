use super::*;
use sha2::{Digest, Sha256};
use std::path::Path;

pub(super) fn digest(bytes: &[u8]) -> String {
    hex_digest(Sha256::digest(bytes).as_slice())
}

pub(super) fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in bytes {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

#[derive(Serialize, Debug)]
#[serde(tag = "status", rename_all = "camelCase")]
pub(super) enum Outcome {
    Saved { path: String },
    Conflict { observed: String },
}

fn commit(
    file: &Path,
    bytes: &[u8],
    expected: Option<&str>,
    root: Option<&Path>,
) -> Result<Outcome, String> {
    let mut previous = None;
    let mut conflict = None;
    // Stage and sync the temporary file first. Check disk contents as late as
    // possible, before the atomic rename. A retry approves only the observed bytes.
    checked_write(file, bytes, |target| {
        let old = match std::fs::read(target) {
            Ok(data) => Some(data),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if let Some(expected) = expected {
            let actual = old.as_deref().map_or_else(|| "missing".to_owned(), digest);
            if actual != expected && old.as_deref() != Some(bytes) {
                conflict = Some(actual);
                return Ok(false);
            }
        }
        let modified = std::fs::metadata(target)
            .and_then(|m| m.modified())
            .map_or(0, millis);
        previous = old.map(|v| (v, modified));
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    if let Some(observed) = conflict {
        return Ok(Outcome::Conflict { observed });
    }
    if let Some(root) = root {
        let previous = previous.as_ref().map(|(old, at)| (old.as_slice(), *at));
        if let Err(e) = history::record_save(
            root,
            file,
            previous,
            bytes,
            millis(std::time::SystemTime::now()),
        ) {
            eprintln!("could not record a version of {}: {e}", file.display());
        }
    }
    Ok(Outcome::Saved {
        path: file.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub(super) async fn save_document(
    app: tauri::AppHandle,
    doc: DocId,
    text: Option<String>,
    path: Option<String>,
    approved: Option<String>,
    state: State<'_, AppState>,
) -> Result<Outcome, String> {
    let open = state.get(doc)?;
    if !open.tree_editable {
        return Err("document is read-only".into());
    }
    let mut meta = state.meta(doc)?;
    let target = path.or_else(|| meta.path.clone()).ok_or("no file chosen")?;
    let root = app.path().app_data_dir().ok();
    let (result, updated) = tauri::async_runtime::spawn_blocking(move || {
        static SAVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = SAVING.lock().map_err(poisoned)?;
        let file = Path::new(&target);
        let same = meta.path.as_ref().is_some_and(|p| p == &target ||
            matches!((file.canonicalize(),Path::new(p).canonicalize()), (Ok(a), Ok(b)) if a == b));
        // A different Save As destination has its own native overwrite dialog.
        let expected = if same {
            Some(approved.as_deref().unwrap_or(&meta.baseline))
        } else {
            None
        };
        let encoded = match text {
            Some(text) if open.editable => Some(meta.endings.encode(&text)),
            None if !open.editable => None,
            _ => return Err("document changed".to_string()),
        };
        let bytes = encoded.as_deref().unwrap_or(open.doc.src());
        let result = commit(file, bytes, expected, root.as_deref())?;
        if matches!(result, Outcome::Saved { .. }) {
            meta.path = Some(target);
            meta.baseline = digest(bytes);
            if let Some(bytes) = encoded {
                meta.endings.decode(bytes);
            }
        }
        Ok::<_, String>((result, meta))
    })
    .await
    .map_err(|e| e.to_string())??;
    if matches!(result, Outcome::Saved { .. }) {
        if let Some(entry) = state.docs.write().map_err(poisoned)?.get_mut(&doc) {
            entry.meta = updated;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflict_approval_expires_and_history_includes_external_changes() {
        let root = std::env::temp_dir().join(format!("json-save-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("a.json");
        let save = |expect: &str| commit(&file, b"44", Some(expect), Some(&root)).unwrap();
        std::fs::write(&file, b"11").unwrap();
        history::record(&root, &file, b"11", 1).unwrap();
        std::fs::write(&file, b"22").unwrap();
        let Outcome::Conflict { observed } = save(&digest(b"11")) else {
            panic!()
        };
        assert_eq!(std::fs::read(&file).unwrap(), b"22");
        std::fs::write(&file, b"33").unwrap();
        assert!(matches!(save(&observed), Outcome::Conflict { .. }));
        assert!(matches!(save(&digest(b"33")), Outcome::Saved { .. }));
        assert_eq!(std::fs::read(&file).unwrap(), b"44");
        let list = history::list(&root, &file);
        assert_eq!(history::read(&root, &file, list[1].at).unwrap(), b"33");
        std::fs::remove_file(&file).unwrap();
        assert!(matches!(save(&digest(b"44")),Outcome::Conflict{observed} if observed=="missing"));
        assert!(!file.exists());
        assert!(matches!(save("missing"), Outcome::Saved { .. }));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }
}
