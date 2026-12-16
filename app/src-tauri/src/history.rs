//! Local version history: a copy of a file is kept every time it is saved,
//! so earlier states can be compared and brought back without git.
//!
//! Copies live in the application's data folder, in one folder per file,
//! named by the time of the save in milliseconds since 1970.

use std::io;
use std::path::{Path, PathBuf};

/// Copies kept per file; the oldest are dropped past this.
pub const MAX_VERSIONS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    /// Time of the save, milliseconds since 1970. Also the version's id.
    pub at: u64,
    pub bytes: u64,
}

/// FNV-1a, written out so folder names stay the same across compiler versions.
fn stable_hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn folder(root: &Path, file: &Path) -> PathBuf {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    root.join("history").join(format!("{:016x}", stable_hash(file.to_string_lossy().as_bytes())))
}

/// Versions of `file`, newest first.
pub fn list(root: &Path, file: &Path) -> Vec<Version> {
    let Ok(entries) = std::fs::read_dir(folder(root, file)) else { return Vec::new() };
    let mut out: Vec<Version> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let at = name.to_str()?.strip_suffix(".json")?.parse().ok()?;
            Some(Version { at, bytes: entry.metadata().ok()?.len() })
        })
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v.at));
    out
}

pub fn version_path(root: &Path, file: &Path, at: u64) -> PathBuf {
    folder(root, file).join(format!("{at}.json"))
}

pub fn read(root: &Path, file: &Path, at: u64) -> io::Result<Vec<u8>> {
    std::fs::read(version_path(root, file, at))
}

/// Keeps `bytes` as the state of `file` at time `at`. Nothing is written when
/// the newest version already holds the same bytes.
pub fn record(root: &Path, file: &Path, bytes: &[u8], at: u64) -> io::Result<()> {
    let dir = folder(root, file);
    std::fs::create_dir_all(&dir)?;
    let versions = list(root, file);
    if let Some(newest) = versions.first() {
        if newest.bytes == bytes.len() as u64 && read(root, file, newest.at)? == bytes {
            return Ok(());
        }
    }
    // Two saves in one millisecond must not overwrite each other.
    let at = versions.first().map_or(at, |newest| at.max(newest.at + 1));
    // Which file this folder belongs to, for anyone looking at it by hand.
    super::write_atomic(&dir.join("source.txt"), file.to_string_lossy().as_bytes())?;
    super::write_atomic(&dir.join(format!("{at}.json")), bytes)?;
    for old in versions.iter().skip(MAX_VERSIONS - 1) {
        let _ = std::fs::remove_file(dir.join(format!("{}.json", old.at)));
    }
    Ok(())
}

/// Called around a save: `previous` is what was on disk before it, and
/// `saved` is what was just written.
pub fn record_save(root: &Path, file: &Path, previous: Option<(&[u8], u64)>, saved: &[u8], now: u64) -> io::Result<()> {
    if let Some((bytes, modified)) = previous {
        // record() skips identical versions, including our own last save.
        record(root, file, bytes, modified.min(now.saturating_sub(1)))?;
    }
    record(root, file, saved, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("json-editor-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keeps_the_original_and_every_distinct_save() {
        let root = temp("keeps");
        let file = root.join("a.json");
        record_save(&root, &file, Some((b"{}", 50)), b"{\"a\":1}", 100).unwrap();
        record_save(&root, &file, Some((b"{\"a\":1}", 100)), b"{\"a\":1}", 200).unwrap();
        record_save(&root, &file, Some((b"{\"a\":1}", 100)), b"{\"a\":2}", 300).unwrap();
        let versions = list(&root, &file);
        assert_eq!(versions.iter().map(|v| v.at).collect::<Vec<_>>(), vec![300, 100, 50]);
        assert_eq!(read(&root, &file, 50).unwrap(), b"{}");
        assert_eq!(read(&root, &file, 300).unwrap(), b"{\"a\":2}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn files_have_separate_histories_and_old_versions_are_dropped() {
        let root = temp("separate");
        let (a, b) = (root.join("a.json"), root.join("b.json"));
        for i in 0..(MAX_VERSIONS as u64 + 5) {
            record(&root, &a, i.to_string().as_bytes(), 1000 + i).unwrap();
        }
        record(&root, &b, b"1", 1).unwrap();
        assert_eq!(list(&root, &a).len(), MAX_VERSIONS);
        assert_eq!(list(&root, &a)[0].at, 1000 + MAX_VERSIONS as u64 + 4);
        assert_eq!(list(&root, &b).len(), 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn saves_in_the_same_millisecond_are_both_kept() {
        let root = temp("same-ms");
        let file = root.join("a.json");
        record(&root, &file, b"1", 7).unwrap();
        record(&root, &file, b"2", 7).unwrap();
        assert_eq!(list(&root, &file).len(), 2);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
