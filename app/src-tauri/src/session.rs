//! The current and previous snapshots share immutable large draft files.
use super::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const BACKUP: &str = "session.previous.json";

#[derive(Serialize)]
pub(super) struct Loaded {
    session: Option<Value>,
    recovered: bool,
    skipped: usize,
}

pub(super) fn draft_path(file: &Path, key: &str) -> Result<PathBuf, String> {
    if key.is_empty() || !key.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
        return Err("Invalid draft".into());
    }
    Ok(file.with_file_name(format!("draft-{key}.json")))
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if path.is_symlink() {
        return Err("Unexpected session link".into());
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn parse(bytes: &[u8]) -> Option<Value> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    (v["version"] == 1 && v["tabs"].is_array() && v["active"].is_u64()).then_some(v)
}

// A malformed file stays available for manual recovery, even when both copies fail.
fn archive(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = format!("recovery-{}.json", save::digest(bytes));
    write_atomic(&file.with_file_name(name), bytes).map_err(|e| e.to_string())
}

// View state is optional. Do not lose a document to a malformed filter or cursor.
fn valid_view(view: &Value) -> bool {
    if !view.is_object() {
        return false;
    }
    (view["filter"].is_null() || view["filter"].is_string())
        && (view["schema"].is_null() || view["schema"].is_string())
        && ["expanded", "pins"].iter().all(|key| {
            view[*key].is_null()
                || view[*key]
                    .as_array()
                    .is_some_and(|items| items.iter().all(Value::is_string))
        })
        && (view["cursor"].is_null()
            || ["column", "line"].iter().all(|key| {
                view["cursor"][*key]
                    .as_u64()
                    .is_some_and(|n| n <= u32::MAX as u64)
            }))
}

fn valid_tab(file: &Path, tab: &Value) -> bool {
    if !matches!(tab.get("path"), Some(Value::String(_) | Value::Null))
        || !matches!(tab.get("text"), Some(Value::String(_) | Value::Null))
        || !(tab["dialect"].is_null() || tab["dialect"].is_string())
    {
        return false;
    }
    let hash = tab["sha256"].as_str();
    if hash.is_none() && !tab["sha256"].is_null() {
        return false;
    }
    if let Some(text) = tab["text"].as_str() {
        return tab["draft"].is_null() && hash.is_none_or(|h| h == save::digest(text.as_bytes()));
    }
    if !tab["path"].is_string() {
        return false;
    }
    if tab["draft"].is_null() {
        return tab["sha256"].is_null();
    }
    let Some(key) = tab["draft"].as_str() else {
        return false;
    };
    let Ok(path) = draft_path(file, key) else {
        return false;
    };
    if path.is_symlink() || !path.is_file() {
        return false;
    }
    // Before 0.1.2 drafts had no digest. Stream new ones on startup only.
    let Some(hash) = hash else {
        return tab["sha256"].is_null();
    };
    let Ok(mut source) = fs::File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => digest.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    save::hex_digest(&digest.finalize()) == hash
}

pub(super) fn load(file: &Path) -> Result<Loaded, String> {
    let current = read(file)?;
    let mut session = current.as_deref().and_then(parse);
    let mut recovered = false;
    let mut skipped = 0;
    let mut previous = None;
    if session.is_none() {
        let backup = read(&file.with_file_name(BACKUP))?;
        session = backup.as_deref().and_then(parse);
        recovered = current.is_some() || backup.is_some();
        if let Some(bytes) = &current {
            archive(file, bytes)?;
        }
        if let Some(bytes) = &backup {
            if session.is_none() {
                archive(file, bytes)?;
            }
        }
    }
    if let Some(s) = &mut session {
        let active = s["active"].as_u64().unwrap() as usize;
        let mut selected = 0;
        let mut tabs = Vec::new();
        for (index, tab) in std::mem::take(s["tabs"].as_array_mut().unwrap())
            .into_iter()
            .enumerate()
        {
            let mut item = if valid_tab(file, &tab) {
                tab
            } else {
                if !recovered {
                    archive(file, current.as_ref().unwrap())?;
                    previous = read(&file.with_file_name(BACKUP))?
                        .as_deref()
                        .and_then(parse);
                    recovered = true;
                }
                // Never pair unnamed scratch documents by index or guess their identity.
                let older = previous
                    .as_ref()
                    .and_then(|p| p["tabs"].as_array())
                    .and_then(|list| {
                        list.iter().find(|old| {
                            (tab["path"].is_string()
                                || (tab["scratch"].is_string() && old["scratch"] == tab["scratch"]))
                                && old["path"] == tab["path"]
                                && (old["draft"].is_string() || old["text"].is_string())
                                && valid_tab(file, old)
                        })
                    });
                let Some(old) = older else {
                    skipped += 1;
                    continue;
                };
                old.clone()
            };
            if item.get("view").is_some_and(|view| !valid_view(view)) {
                item["view"] = serde_json::json!({});
            }
            if index == active {
                selected = tabs.len();
            }
            tabs.push(item);
        }
        s["active"] = selected.into();
        s["tabs"] = tabs.into();
        if recovered {
            // Repair only the primary. A second interruption must leave the backup intact.
            write_atomic(file, &serde_json::to_vec(s).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(Loaded {
        session,
        recovered,
        skipped,
    })
}

fn keys(s: &Value) -> impl Iterator<Item = &str> {
    s["tabs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tab| tab["draft"].as_str())
}

fn publish(file: &Path, session: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(session).map_err(|e| e.to_string())?;
    let current = read(file)?;
    if current.as_deref() == Some(&bytes) {
        return Ok(());
    }
    let backup = file.with_file_name(BACKUP);
    let mut retired = Vec::new();
    if let Some(old) = current {
        if let Some(prev) = parse(&old) {
            if let Some(prior) = read(&backup)? {
                if let Some(stale) = parse(&prior) {
                    for key in keys(&stale) {
                        if !keys(&prev).chain(keys(session)).any(|k| k == key) {
                            if let Ok(path) = draft_path(file, key) {
                                retired.push(path);
                            }
                        }
                    }
                } else {
                    archive(file, &prior)?;
                }
            }
            write_atomic(&backup, &old).map_err(|e| e.to_string())?;
        } else {
            archive(file, &old)?;
        }
    }
    write_atomic(file, &bytes).map_err(|e| e.to_string())?;
    for path in retired {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

pub(super) fn persist(file: &Path, data: &str, state: &AppState) -> Result<(), String> {
    static LAUNCH: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let launch = LAUNCH.get_or_init(|| millis(std::time::SystemTime::now()));
    let mut session = parse(data.as_bytes()).ok_or("Invalid session")?;
    for tab in session["tabs"].as_array_mut().unwrap() {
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
            let key = format!("{launch}-{}-{}", std::process::id(), open.revision);
            let path = draft_path(file, &key)?;
            let bytes = open.doc.src();
            if open.draft_hash.get().is_none()
                || fs::metadata(&path).map_or(true, |m| m.len() != bytes.len() as u64)
            {
                write_atomic(&path, bytes).map_err(|e| e.to_string())?;
            }
            tab["sha256"] = open
                .draft_hash
                .get_or_init(|| save::digest(bytes))
                .clone()
                .into();
            tab["draft"] = key.into();
            tab.as_object_mut().unwrap().remove("large");
        } else if let Some(text) = tab["text"].as_str() {
            tab["sha256"] = save::digest(text.as_bytes()).into();
        }
    }
    publish(file, &session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(name: &str, test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!("json-session-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        test(&dir.join(SESSION_FILE));
        fs::remove_dir_all(dir).unwrap();
    }
    fn session(tabs: Value) -> Value {
        json!({"version":1,"active":0,"tabs":tabs})
    }
    fn scratch(text: &str) -> Value {
        json!({"path":null,"scratch":"id","text":text,"sha256":save::digest(text.as_bytes())})
    }
    #[test]
    fn legacy_snapshot_and_repeated_quit_survive_truncation() {
        fixture("truncated", |file| {
            let legacy = session(json!([{"path":null,"text":"żółć"}]));
            let next = session(json!([scratch("new")]));
            publish(file, &legacy).unwrap();
            publish(file, &next).unwrap();
            publish(file, &next).unwrap();
            fs::write(file, b"{").unwrap();
            let recovered = load(file).unwrap();
            assert!(recovered.recovered);
            assert_eq!(recovered.session.unwrap(), legacy);
            assert_eq!(load(file).unwrap().session.unwrap(), legacy);
            assert_eq!(
                fs::read(file.with_file_name(format!("recovery-{}.json", save::digest(b"{"))))
                    .unwrap(),
                b"{"
            );
        });
    }
    #[test]
    fn corruption_in_both_snapshots_is_reported_and_archived() {
        fixture("both", |file| {
            assert!(!load(file).unwrap().recovered);
            fs::write(file, b"bad").unwrap();
            fs::write(file.with_file_name(BACKUP), b"[]").unwrap();
            let result = load(file).unwrap();
            assert!(result.recovered && result.session.is_none());
            publish(file, &session(json!([]))).unwrap();
            for bytes in [b"bad".as_slice(), b"[]"] {
                assert_eq!(
                    fs::read(file.with_file_name(format!("recovery-{}.json", save::digest(bytes))))
                        .unwrap(),
                    bytes
                );
            }
        });
    }
    #[test]
    fn partial_recovery_preserves_current_tabs_and_active_selection() {
        fixture("mixed", |file| {
            let mut damaged = scratch("before");
            damaged["text"] = "after".into();
            let mut live = session(
                json!([{"path":"/missing","draft":"1-7","text":null},damaged,{"path":"/current","text":"latest"}]),
            );
            live["active"] = 2.into();
            publish(file, &session(json!([scratch("old")]))).unwrap();
            publish(file, &live).unwrap();
            let result = load(file).unwrap();
            assert!(result.recovered);
            assert_eq!(result.skipped, 1);
            let restored = result.session.unwrap();
            assert_eq!(restored["active"], 1);
            assert_eq!(restored["tabs"][0]["text"], "old");
            assert_eq!(restored["tabs"][1]["text"], "latest");
        });
    }
    #[test]
    fn large_draft_falls_back_to_matching_path_including_original_baseline() {
        fixture("large", |file| {
            let state = AppState::default();
            let make = |bytes: &[u8]| {
                let id = state
                    .insert(
                        Arc::new(Open::new(bytes.to_vec(), false)),
                        Meta {
                            baseline: "old-disk".into(),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                persist(
                    file,
                    &session(json!([{"path":"/sample","large":id,"draftId":id,"text":null}]))
                        .to_string(),
                    &state,
                )
                .unwrap();
                let result = load(file).unwrap().session.unwrap();
                draft_path(file, result["tabs"][0]["draft"].as_str().unwrap()).unwrap()
            };
            let old = make(b"11");
            let recent = make(b"22");
            assert!(old.exists());
            fs::write(&recent, b"33").unwrap();
            let result = load(file).unwrap();
            assert!(result.recovered);
            let snapshot = result.session.unwrap();
            let tab = &snapshot["tabs"][0];
            assert_eq!(tab["baseline"], "old-disk");
            assert_eq!(
                draft_path(file, tab["draft"].as_str().unwrap()).unwrap(),
                old
            );
            assert_eq!(fs::read(&old).unwrap(), b"11");
            publish(file, &session(json!([]))).unwrap();
            assert!(old.exists());
            publish(file, &session(json!([scratch("new")]))).unwrap();
            assert!(!old.exists());
        });
    }
    #[test]
    fn invalid_view_is_reset_without_dropping_the_draft() {
        fixture("view", |file| {
            let mut tab = scratch("[]");
            tab["view"] = json!({"pins":42,"cursor":"oops"});
            publish(file, &session(json!([tab]))).unwrap();
            let result = load(file).unwrap().session.unwrap();
            assert_eq!(result["tabs"][0]["text"], "[]");
            assert_eq!(result["tabs"][0]["view"], json!({}));
        });
    }

    #[test]
    fn backup_failure_preserves_primary() {
        fixture("failure", |file| {
            let old = session(json!([scratch("safe")]));
            publish(file, &old).unwrap();
            fs::create_dir(file.with_file_name(BACKUP)).unwrap();
            assert!(publish(file, &session(json!([]))).is_err());
            assert_eq!(load(file).unwrap().session.unwrap(), old);
        });
    }
}
