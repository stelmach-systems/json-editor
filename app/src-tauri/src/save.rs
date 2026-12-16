use super::*;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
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

// Shared by conflict detection, version history and draft verification. No
// additional full-size buffer, even if a different process replaced the file.
pub(super) fn digest_stream(mut input: impl Read, mut output: impl Write) -> io::Result<String> {
    let mut buffer = vec![0; 128 * 1024];
    let mut hash = Sha256::new();
    loop {
        match input.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                hash.update(&buffer[..n]);
                output.write_all(&buffer[..n])?;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(hex_digest(&hash.finalize()))
}

#[derive(Serialize, Debug)]
#[serde(tag = "status", rename_all = "camelCase")]
pub(super) enum Outcome {
    Saved { path: String, history: bool },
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
        let actual = match std::fs::File::open(target) {
            Ok(mut original) => {
                let info = original.metadata()?;
                if !info.is_file() {
                    return Err(io::Error::other("not a regular file"));
                }
                let hash = digest_stream(&mut original, io::sink())?;
                previous = Some((original, info.modified().map_or(0, millis), hash.clone()));
                hash
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => "missing".into(),
            Err(e) => return Err(e),
        };
        if expected.is_some_and(|baseline| baseline != actual) && actual != digest(bytes) {
            conflict = Some(actual);
            return Ok(false);
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    if let Some(observed) = conflict {
        return Ok(Outcome::Conflict { observed });
    }
    let history = root.is_some_and(|root| {
        let now = millis(std::time::SystemTime::now());
        // Atomic replacement leaves the old inode readable through its open
        // descriptor. Recheck the digest before publishing a historical copy.
        if let Some((original, modified, hash)) = previous {
            if history::record_original(
                root,
                file,
                original,
                &hash,
                modified.min(now.saturating_sub(1)),
            )
            .is_err()
            {
                return false;
            }
        }
        history::record(root, file, bytes, now).is_ok()
    });
    Ok(Outcome::Saved {
        history,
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
    fn interruption_after_sync_keeps_complete_original() {
        const CHILD: &str = "JSON_EDITOR_TEST_INTERRUPTION";
        if let Some(path) = std::env::var_os(CHILD) {
            checked_write(Path::new(&path), b"replacement", |_| std::process::exit(42)).unwrap();
            panic!("unexpected commit");
        }
        let dir = std::env::temp_dir().join(format!("json-interrupted-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("original.json");
        write_atomic(&file, b"original").unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "save::tests::interruption_after_sync_keeps_complete_original",
            ])
            .env(CHILD, &file)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(42));
        assert_eq!(std::fs::read(&file).unwrap(), b"original");
        write_atomic(&file, b"retry").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"retry");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_check_preserves_original_and_removes_private_stage() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("json-failed-stage-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("a.json");
        write_atomic(&file, b"old").unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        let result = checked_write(&file, b"new", |_| {
            Err(std::io::Error::other("simulated failure"))
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn valid_links_keep_permissions_and_dangling_links_are_not_replaced() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = std::env::temp_dir().join(format!("json-save-link-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let link = dir.join("link");
        let target = dir.join("target");
        symlink(&target, &link).unwrap();
        assert!(write_atomic(&link, b"oops").is_err());
        assert!(link.is_symlink() && !target.exists());
        write_atomic(&target, b"old").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
        let status = commit(&link, b"new", None, Some(&target)).unwrap();
        assert!(matches!(status, Outcome::Saved { history: false, .. }));
        assert_eq!(
            target.metadata().unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert!(link.is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn streaming_history_captures_original_and_deduplicates_across_blocks() {
        let root = std::env::temp_dir().join(format!("json-stream-save-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("test.json");
        let original = vec![b'a'; 1024 * 1024 + 1];
        let mut changed = original.clone();
        *changed.last_mut().unwrap() = b'b';
        std::fs::write(&path, &original).unwrap();
        let save = |baseline: &[u8]| {
            commit(&path, &changed, Some(&digest(baseline)), Some(&root)).unwrap()
        };
        assert!(matches!(
            save(&original),
            Outcome::Saved { history: true, .. }
        ));
        assert!(matches!(
            save(&changed),
            Outcome::Saved { history: true, .. }
        ));
        let list = history::list(&root, &path);
        assert_eq!(list.len(), 2);
        assert_eq!(history::read(&root, &path, list[1].at).unwrap(), original);
        assert_eq!(history::read(&root, &path, list[0].at).unwrap(), changed);
        std::fs::remove_dir_all(&root).unwrap();
    }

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
