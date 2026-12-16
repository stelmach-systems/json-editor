use super::*;
use std::path::Path;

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
        let normalize = |s: &str| s.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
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

// Capture an immutable source revision before scheduling the worker.
pub fn transfer_source(
    op: &tree_edit::TreeOp,
    state: &AppState,
) -> Result<Option<Arc<Open>>, String> {
    let tree_edit::TreeOp::Transfer {
        source, revision, ..
    } = op
    else {
        return Ok(None);
    };
    let src = state.get(*source)?;
    if src.revision != *revision {
        return Err("mergeConflict".into());
    }
    Ok(Some(src))
}

pub fn prepare(
    op: tree_edit::TreeOp,
    source: Option<Arc<Open>>,
    dst: &Open,
) -> Result<tree_edit::TreeOp, String> {
    use tree_edit::TreeOp;
    let TreeOp::Transfer {
        line,
        from,
        to,
        replace,
        before,
        ..
    } = op
    else {
        return Ok(op);
    };
    let src = source.ok_or("mergeConflict")?;
    if line {
        return Ok(TreeOp::Prepared(line_diff::merge(
            &src, dst, from, to, replace,
        )?));
    }
    if !src.doc.is_valid() || !dst.doc.is_valid() || src.warnings.count > 0 || dst.warnings.count > 0 {
        return Err("mergeConflict".into());
    }
    let node = NodeId::try_from(to).map_err(|_| "invalidTarget")?;
    dst.check_node(node)?;
    let Some(id) = from else {
        return Ok(TreeOp::Remove { nodes: vec![node] });
    };
    let id = NodeId::try_from(id).map_err(|_| "invalidTarget")?;
    src.check_node(id)?;
    let bytes = src.doc.text(id);
    if bytes.len() > 64 * 1024 * 1024
        || src
            .doc
            .key(id)
            .is_some_and(|k| k.len() > MAX_EDITABLE_BYTES)
    {
        return Err("tooLarge".into());
    }
    let value = std::str::from_utf8(bytes)
        .map_err(|_| "invalidValue")?
        .to_owned();
    let key = if replace { None } else { key_value(&src, id) };
    let plan = tree_edit::plan(
        &dst.doc,
        &TreeOp::Merge {
            node,
            value,
            before,
            key,
            replace,
        },
    )?;
    let size = plan.edits.iter().fold(dst.doc.src().len(), |n, e| {
        n - (e.end - e.start) + e.insert.len()
    });
    if size
        > if dst.editable {
            MAX_EDITABLE_BYTES
        } else {
            1_000_000_000
        }
    {
        return Err("tooLarge".into());
    }
    Ok(TreeOp::Prepared(plan))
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
    let transfer = op
        .as_ref()
        .map(|o| transfer_source(o, &state))
        .transpose()?
        .flatten();
    let source = snapshot.map(|id| state.get(id)).transpose()?;
    let start = Instant::now();
    let next = tauri::async_runtime::spawn_blocking(move || {
        let op = op.map(|o| prepare(o, transfer, &old)).transpose()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_checks_source_revision_and_allows_native_undo() {
        let state = AppState::default();
        let src = Arc::new(Open::new(b"[1,3]".to_vec(), false));
        let source = state.insert(src.clone(), Meta::default()).unwrap();
        let op = |revision| tree_edit::TreeOp::Transfer {
            source,
            revision,
            line: false,
            from: Some(2),
            to: 2,
            replace: true,
            before: None,
        };
        assert!(transfer_source(&op(src.revision + 1), &state).is_err());
        let mut dst = Open::new(b"[1,2]".to_vec(), false);
        dst.tree_editable = true;
        let change = op(src.revision);
        let source = transfer_source(&change, &state).unwrap();
        let plan = prepare(change, source, &dst).unwrap();
        let next = undo::change(&dst, Some(plan), None).unwrap();
        assert_eq!(next.doc.src(), b"[1,3]");
        let back = undo::change(&next, None, Some(undo::Direction::Undo)).unwrap();
        assert_eq!(back.doc.src(), dst.doc.src());
    }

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
