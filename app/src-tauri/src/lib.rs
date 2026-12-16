//! Tauri shell: documents live here in Rust and the interface only ever
//! receives the rows and lines that are currently visible.

mod diagnostics;
mod columns;
mod endings;
mod save;
mod history;
mod modes;
mod inspect;
mod navigation;
mod bulk;
mod exchange;
mod paging;
mod overview;
mod catalog;
mod schema_files;
mod line_diff;
mod paths;
mod tree_edit;
mod undo;
mod tree;
mod versions;
mod session;
mod tools;
mod updates;

use jsoncore::{detect_indent, Dialect, Document, Kind, LineIndex, NodeId, Problem, Style, NONE};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tauri::{Emitter, Manager, State};

/// Long lines split into virtual text rows on UTF-8 boundaries.
const WRAP_BYTES: usize = 160;
const MAX_LINE_BYTES: usize = 4000;
const MAX_PREVIEW_BYTES: usize = 160;
const MAX_DIAGNOSTICS_SENT: usize = 200;
const MAX_ROWS_PER_CALL: usize = 1000;
const MAX_LINES_PER_CALL: usize = 500;
/// Largest file loaded into the editing component. Bigger files open in the
/// read-only viewport, which never holds more than a screen of text.
const MAX_EDITABLE_BYTES: usize = 20 * 1024 * 1024;
const SESSION_FILE: &str = "session.json";
const MAX_SEARCH_HITS: usize = 200;
/// Upper bound on elements a query may select for extraction.
const MAX_QUERY_NODES: usize = 1_000_000;

type DocId = u32;

/// Text and index of one document at one moment; replaced on every edit.
struct Open {
    doc: Document,
    warnings: diagnostics::Warnings,
    history: undo::History,
    focus: Option<NodeId>,
    lines: LineIndex,
    wraps: Vec<(usize,usize)>,
    editable: bool,
    tree_editable: bool,
    revision: u32,
    // Undo restores a content state, but always creates a fresh IPC revision.
    state_id: u32,
    draft_hash: std::sync::OnceLock<String>,
    wide_counts: std::sync::Mutex<HashMap<NodeId, usize>>,
    array_positions: std::sync::Mutex<HashMap<NodeId, Vec<NodeId>>>,
    columns: columns::Columns,
    tree: std::sync::Mutex<tree::Projection>,
    grid: std::sync::Mutex<Option<tools::Grid>>,
}

/// What must survive edits: where the document is saved and in what form.
#[derive(Clone, Default)]
struct Meta {
    /// `None` for a scratch document that has never been saved.
    path: Option<String>,
    baseline: String,
    endings: endings::Endings,
}

struct Entry {
    open: Arc<Open>,
    meta: Meta,
}

#[derive(Default)]
struct AppState {
    docs: RwLock<HashMap<DocId, Entry>>,
    next_id: AtomicU32,
}

fn poisoned<T>(_: T) -> String {
    "state lock poisoned".to_string()
}

impl AppState {
    fn get(&self, id: DocId) -> Result<Arc<Open>, String> {
        self.docs
            .read()
            .map_err(poisoned)?
            .get(&id)
            .map(|e| e.open.clone())
            .ok_or_else(|| "document is not open".to_string())
    }

    fn meta(&self, id: DocId) -> Result<Meta, String> {
        self.docs
            .read()
            .map_err(poisoned)?
            .get(&id)
            .map(|e| e.meta.clone())
            .ok_or_else(|| "document is not open".to_string())
    }

    fn insert(&self, open: Arc<Open>, meta: Meta) -> Result<DocId, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.docs.write().map_err(poisoned)?.insert(id, Entry { open, meta });
        Ok(id)
    }
}

impl Open {
    #[cfg(test)]
    fn new(text: Vec<u8>, editable: bool) -> Self {
        Self::parse(text, editable, Dialect::Json)
    }

    fn parse(text: Vec<u8>, editable: bool, dialect: Dialect) -> Self {
        let doc = Document::parse_as(text, dialect);
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let layout = || {
            let lines = LineIndex::new(doc.src());
            let wraps = if editable { vec![] } else { overview::wraps(doc.src(), &lines) };
            (lines, wraps)
        };
        let ((lines, wraps), warnings) = if doc.src().len() >= 8 * 1024 * 1024 && !doc.nodes.is_empty() {
            std::thread::scope(|scope| {
                let worker = std::thread::Builder::new().spawn_scoped(scope, layout);
                let warnings = diagnostics::duplicates(&doc);
                let index = worker.ok().and_then(|w| w.join().ok()).unwrap_or_else(layout);
                (index, warnings)
            })
        } else {
            (layout(), diagnostics::duplicates(&doc))
        };
        let revision = NEXT.fetch_add(1, Ordering::Relaxed);
        Open {
            doc, warnings, lines, wraps, editable, tree_editable: editable, revision, state_id: revision,
            columns: Default::default(), wide_counts: Default::default(), array_positions: Default::default(), draft_hash: Default::default(), history: Default::default(), focus: None, tree: Default::default(), grid: Default::default(),
        }
    }

    // A results page may request hundreds of paths near the end of one array.
    // Index every 512th sibling once per revision, keeping small arrays cheap.
    fn sibling_index(&self, id: NodeId) -> Option<usize> {
        const STEP: usize = 512;
        let parent = self.doc.node(id).parent;
        if parent == NONE || id - parent < 4096 { return self.doc.index_in_parent(id); }
        let Ok(mut cache) = self.array_positions.lock() else { return self.doc.index_in_parent(id); };
        if cache.len() >= 128 && !cache.contains_key(&parent) { cache.clear(); }
        let positions = cache.entry(parent).or_insert_with(|| self.doc.children(parent).step_by(STEP).collect());
        let block = positions.partition_point(|&item| item <= id).checked_sub(1)?;
        let mut current = positions[block];
        let mut index = block * STEP;
        while current < id {
            current = self.doc.node(current).next;
            index += 1;
        }
        (current == id).then_some(index)
    }

    fn child_count(&self, id: NodeId) -> usize {
        // Count small branches directly. Cache expensive counts for this immutable revision.
        let count = || self.doc.children(id).count();
        if self.doc.node(id).next - id < 4096 { return count(); }
        let Ok(mut cache) = self.wide_counts.lock() else { return count(); };
        if cache.len() >= 4096 { cache.clear(); }
        *cache.entry(id).or_insert_with(count)
    }

    fn line_bytes(&self, line: usize) -> &[u8] {
        &self.doc.src()[self.lines.range(line, 1)]
    }

    fn check_node(&self, node: NodeId) -> Result<(), String> {
        if (node as usize) < self.doc.nodes.len() {
            Ok(())
        } else {
            Err("unknown node".to_string())
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: NodeId,
    parent: Option<NodeId>,
    /// Key text without quotes, or the array index.
    label: Option<String>,
    /// The row is an object member, so its label can be renamed.
    has_key: bool,
    kind: &'static str,
    /// Shortened scalar source, or a label built from object fields.
    preview: String,
    child_count: Option<usize>,
    /// Zero-based line where the member (its key, if any) starts.
    line: usize,
    /// Column on that line in UTF-16 units.
    column: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticInfo {
    line: usize,
    /// Column in UTF-16 units.
    column: usize,
    problem: &'static str,
    repairable: bool,
    node: Option<NodeId>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocInfo {
    indent: String,
    dialect: &'static str,
    id: DocId,
    path: Option<String>,
    bytes: usize,
    node_count: usize,
    line_count: usize,
    wraps: Vec<(usize,usize)>,
    parse_ms: f64,
    diagnostic_count: usize,
    warning_count: usize,
    diagnostics: Vec<DiagnosticInfo>,
    root: Option<Row>,
    editable: bool,
    tree_editable: bool,
    revision: u32,
    state_id: u32,
    can_undo: bool,
    can_redo: bool,
    focus: Option<NodeId>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Opened {
    info: DocInfo,
    /// Full text for the editing component; absent for read-only documents.
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Transform {
    Format,
    Minify,
    Repair,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Transformed {
    text: String,
    fixed: usize,
    remaining: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Crumb {
    id: NodeId,
    label: String,
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Object => "object",
        Kind::Array => "array",
        Kind::String => "string",
        Kind::Number => "number",
        Kind::True | Kind::False => "boolean",
        Kind::Null => "null",
        Kind::Invalid => "invalid",
    }
}

fn problem_name(p: Problem) -> &'static str {
    match p {
        Problem::TrailingComma => "trailingComma",
        Problem::MissingComma => "missingComma",
        Problem::MissingColon => "missingColon",
        Problem::MissingValue => "missingValue",
        Problem::SingleQuotedString => "singleQuotedString",
        Problem::UnquotedKey => "unquotedKey",
        Problem::Comment => "comment",
        Problem::UnterminatedString => "unterminatedString",
        Problem::UnterminatedComment => "unterminatedComment",
        Problem::UnclosedContainer => "unclosedContainer",
        Problem::MismatchedClose => "mismatchedClose",
        Problem::InvalidEscape => "invalidEscape",
        Problem::InvalidUnicodeEscape => "invalidUnicodeEscape",
        Problem::UnescapedControl => "unescapedControl",
        Problem::InvalidUtf8 => "invalidUtf8",
        Problem::InvalidNumber => "invalidNumber",
        Problem::InvalidLiteral => "invalidLiteral",
        Problem::UnexpectedCharacter => "unexpectedCharacter",
        Problem::ContentAfterRoot => "contentAfterRoot",
        Problem::EmptyDocument => "emptyDocument",
        Problem::EmptyRecord => "emptyRecord",
        Problem::UnexpectedBom => "unexpectedBom",
    }
}

/// Lossy text of at most `max` bytes, cut on a character boundary.
fn clip(bytes: &[u8], max: usize) -> String {
    if bytes.len() <= max {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut end = max;
    // Do not split a UTF-8 sequence: back up over continuation bytes.
    while end > 0 && (bytes[end] & 0xC0) == 0x80 {
        end -= 1;
    }
    let mut s = String::from_utf8_lossy(&bytes[..end]).into_owned();
    s.push('…');
    s
}

fn key_label(open: &Open, id: NodeId) -> Option<String> {
    open.doc
        .key(id)
        .map(|k| clip(jsoncore::string_value(k).as_bytes(), MAX_PREVIEW_BYTES))
}

/// The key as the string it denotes, with escapes resolved.
fn key_value(open: &Open, id: NodeId) -> Option<String> {
    open.doc
        .key(id)
        .map(|k| jsoncore::string_value(k).into_owned())
}

fn make_row(open: &Open, id: NodeId, index: Option<usize>) -> Row {
    let node = open.doc.node(id);
    let container = matches!(node.kind, Kind::Object | Kind::Array);
    let anchor = if node.key_start == NONE { node.start } else { node.key_start };
    let (line, byte_col) = open.lines.line_col(anchor);
    Row {
        id,
        parent: (node.parent != NONE).then_some(node.parent),
        // Keys are shown as the text they denote (escapes resolved), which is
        // also what renaming takes as input.
        label: key_label(open, id)
            .or_else(|| index.map(|i| i.to_string())),
        has_key: node.key_start != NONE,
        kind: kind_name(node.kind),
        preview: match node.kind {
            Kind::Object => tree::summary(&open.doc, id),
            Kind::Array => String::new(),
            _ => clip(open.doc.text(id), MAX_PREVIEW_BYTES),
        },
        child_count: container.then(|| open.child_count(id)),
        line,
        // Native viewport coordinates use bytes to avoid scanning a minified document.
        column: if open.editable { open.column16(line, byte_col) } else { byte_col as usize },
    }
}

fn doc_info(id: DocId, open: &Open, meta: &Meta, parse_ms: f64) -> DocInfo {
    let mut diagnostics = diagnostics::collect(open);
    let hidden_bom = open.editable && open.doc.dialect == Dialect::Jsonl && meta.endings.bom;
    if hidden_bom {
        diagnostics.insert(
            0,
            DiagnosticInfo {
                line: 0,
                column: 0,
                problem: "unexpectedBom",
                repairable: false,
                node: None,
            },
        );
    }
    DocInfo {
        indent: detect_indent(&open.doc.src()[..open.doc.src().len().min(65536)]).to_string(),
        dialect: open.doc.dialect.name(),
        id,
        path: meta.path.clone(),
        bytes: open.doc.src().len(),
        node_count: open.doc.nodes.len(),
        line_count: open.lines.line_count(),
        wraps:open.wraps.clone(),
        parse_ms,
        diagnostic_count: open.doc.diagnostics.len() + usize::from(hidden_bom),
        warning_count: open.warnings.count,
        diagnostics,
        root: open.doc.root().map(|id| make_row(open, id, None)),
        editable: open.editable,
        tree_editable: open.tree_editable,
        revision: open.revision,
        state_id: open.state_id,
        can_undo: open.history.can_undo(),
        can_redo: open.history.can_redo(),
        focus: open.focus,
    }
}

fn opened(id: DocId, open: &Open, meta: &Meta, parse_ms: f64) -> Opened {
    Opened {
        info: doc_info(id, open, meta, parse_ms),
        text: open.editable.then(|| String::from_utf8_lossy(open.doc.src()).into_owned()),
    }
}

#[tauri::command]
async fn open_document(
    app: tauri::AppHandle,
    path: String,
    draft: Option<String>,
    raw: Option<String>,
    baseline: Option<String>,
    dialect: Option<String>,
    state: State<'_, AppState>,
) -> Result<Opened, String> {
    let auto = dialect.is_none() && !path.to_ascii_lowercase().ends_with(".json");
    let dialect = dialect
        .as_deref()
        .map(Dialect::from_name)
        .unwrap_or_else(|| modes::for_path(&path));
    let restoring = draft.is_some() || raw.is_some();
    let read_path = match draft {
        Some(key) => session::draft_path(&session_path(&app)?, &key)?,
        None => std::path::PathBuf::from(&path),
    };
    let (open, meta, parse_ms) = tauri::async_runtime::spawn_blocking(move || {
        let mut bytes = match raw {
            Some(raw) => raw.into_bytes(),
            None => paging::load(&read_path, &app)?,
        };
        if bytes.len() > jsoncore::MAX_LEN {
            return Err("file is larger than 4 GiB".to_string());
        }
        let started = Instant::now();
        let utf8 = std::str::from_utf8(&bytes).is_ok();
        // Extremely long lines are cheap in the native tree and expensive to lay out in WebKit.
        let editable = bytes.len() <= MAX_EDITABLE_BYTES && utf8
            && (bytes.len() <= 10 * 1024 * 1024 || bytes.split(|&b| b == b'\n').all(|line| line.len() <= 1024 * 1024));
        let baseline = if restoring { baseline.unwrap_or_default() } else { save::digest(&bytes) };
        let mut meta = Meta { path: Some(path), baseline, ..Meta::default() };
        if editable {
            bytes = meta.endings.decode(bytes);
        }
        let detected = if auto && dialect == Dialect::Json && bytes.len() <= MAX_EDITABLE_BYTES {
            modes::detect(&bytes)
        } else { dialect };
        let mut open = Open::parse(bytes, editable, detected);
        open.tree_editable = utf8 && (!detected.source_only() || editable) && open.doc.src().len() <= 1_000_000_000;
        Ok((open, meta, started.elapsed().as_secs_f64() * 1000.0))
    })
    .await
    .map_err(|e| e.to_string())??;

    let open = Arc::new(open);
    let id = state.insert(open.clone(), meta.clone())?;
    Ok(opened(id, &open, &meta, parse_ms))
}

fn millis(time: std::time::SystemTime) -> u64 {
    time.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionInfo {
    /// Time of the save in milliseconds since 1970; identifies the version.
    at: u64,
    bytes: u64,
    changes: Option<usize>,
}

/// Load dates first. The comparison panel requests counts incrementally.
#[tauri::command]
async fn list_versions(app: tauri::AppHandle, path: String) -> Result<Vec<VersionInfo>, String> {
    let root = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        history::list(&root,std::path::Path::new(&path)).into_iter()
            .map(|v|VersionInfo{at:v.at,bytes:v.bytes,changes:None}).collect()
    }).await.map_err(|e|e.to_string())
}

/// History previews are immutable, even when opened in a tab.
#[tauri::command]
async fn open_version(app: tauri::AppHandle, path: String, at: u64, state: State<'_, AppState>) -> Result<Opened, String> {
    let root = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let bytes = history::read(&root, std::path::Path::new(&path), at).map_err(|e| e.to_string())?;
    versions::snapshot(bytes, modes::for_path(&path), &state).await
}

/// Creates a scratch document that is not tied to a file yet.
#[tauri::command]
async fn new_document(
    text: String,
    dialect: Option<String>,
    state: State<'_, AppState>,
) -> Result<Opened, String> {
    let open = tauri::async_runtime::spawn_blocking(move || {
        Open::parse(
            text.replace("\r\n", "\n").into_bytes(),
            true,
            Dialect::from_name(dialect.as_deref().unwrap_or_default()),
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    let open = Arc::new(open);
    let meta = Meta::default();
    let id = state.insert(open.clone(), meta.clone())?;
    Ok(opened(id, &open, &meta, 0.0))
}

#[tauri::command]
fn close_document(doc: DocId, state: State<'_, AppState>) -> Result<(), String> {
    state.docs.write().map_err(poisoned)?.remove(&doc);
    Ok(())
}

/// Replaces the text of a document after an edit and re-indexes it.
#[tauri::command]
async fn set_text(doc: DocId, text: String, state: State<'_, AppState>) -> Result<DocInfo, String> {
    let current = state.get(doc)?;
    let dialect = current.doc.dialect;
    if !current.editable {
        return Err("document is read-only".to_string());
    }
    let (open, parse_ms) = tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let open = Open::parse(text.into_bytes(), true, dialect);
        (open, started.elapsed().as_secs_f64() * 1000.0)
    })
    .await
    .map_err(|e| e.to_string())?;
    let open = Arc::new(open);
    let mut docs = state.docs.write().map_err(poisoned)?;
    // The tab may have been closed while the text was being indexed.
    let entry = docs.get_mut(&doc).ok_or("document is not open")?;
    if entry.open.revision != current.revision {
        return Err("treeBusy".into());
    }
    entry.open = open.clone();
    Ok(doc_info(doc, &open, &entry.meta, parse_ms))
}

/// Writes `bytes` so that a crash cannot leave half a file: the data goes to
/// a temporary file that then replaces the target.
fn write_atomic(target: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    checked_write(target, bytes, |_| Ok(true))
}

fn checked_write(target: &std::path::Path, bytes: &[u8],
    check: impl FnOnce(&std::path::Path) -> std::io::Result<bool>) -> std::io::Result<()> {
    use std::io::Write;
    stage_with(target, |file| file.write_all(bytes), check)
}

fn stage_with(target: &std::path::Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
    check: impl FnOnce(&std::path::Path) -> std::io::Result<bool>) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    // Preserve valid links and never replace a dangling link or a special file.
    let target = match std::fs::canonicalize(target) {
        Ok(path) => path,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !target.is_symlink() => target.to_owned(),
        Err(e) => return Err(e),
    };
    let permissions = match std::fs::metadata(&target) {
        Ok(m) if m.is_file() => Some(m.permissions()),
        Ok(_) => return Err(std::io::Error::other("not a regular file")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let dir = target.parent().ok_or_else(|| std::io::Error::other("file has no parent folder"))?;
    static TEMP_ID: AtomicU32 = AtomicU32::new(0);
    let (temp, mut file) = loop {
        let nonce = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(".json-editor.{}.{nonce}.tmp", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        write(&mut file)?;
        if let Some(permissions) = permissions { file.set_permissions(permissions)?; }
        file.sync_all()?;
        if !check(&target)? { return std::fs::remove_file(&temp); }
        std::fs::rename(&temp, &target)?;
        // Some volumes do not support directory sync. The rename has already committed.
        let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Formats, minifies or repairs `text` and returns the result; the caller
/// applies it as one undoable edit.
#[tauri::command]
async fn transform(
    text: String,
    dialect: String,
    kind: Transform,
    indent: Option<String>,
    prefix: Option<String>,
) -> Result<Transformed, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let doc = Document::parse_as(text.into_bytes(), Dialect::from_name(&dialect));
        if doc.dialect.source_only() { return Err("invalid".to_owned()); }
        let (bytes, fixed, remaining) = match kind {
            Transform::Repair => {
                let r = jsoncore::repair(&doc);
                (r.text, r.fixed, r.remaining)
            }
            Transform::Format | Transform::Minify => {
                if !doc.is_valid() { return Err("invalid".to_owned()); }
                let indent = indent.filter(|i| matches!(i.as_str(), "  " | "    " | "\t"))
                    .unwrap_or_else(|| detect_indent(doc.src()));
                let prefix = prefix.unwrap_or_default();
                if !prefix.bytes().all(|b| matches!(b, b' ' | b'\t')) { return Err("invalid".into()); }
                let style = if matches!(kind, Transform::Minify) { Style::Minified } else { Style::Pretty(&indent) };
                let out = jsoncore::format_limited(&doc, style, &prefix, 32 * 1024 * 1024).ok_or("tooLarge")?;
                (out, 0, 0)
            }
        };
        let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        Ok(Transformed { text, fixed, remaining })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Breadcrumb for the element under the cursor.
#[tauri::command]
fn path_at(doc: DocId, line: usize, column: usize, state: State<'_, AppState>) -> Result<Vec<Crumb>, String> {
    let open = state.get(doc)?;
    if line >= open.lines.line_count() {
        return Ok(Vec::new());
    }
    let offset = open.byte_offset(line, column);
    Ok(open.doc.node_at(offset).map(|id| crumbs(&open, id)).unwrap_or_default())
}

/// Virtual text rows, including continuations of long lines.
#[tauri::command]
fn lines(doc: DocId, revision: u32, first: usize, count: usize, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let open = state.get(doc)?;
    if open.revision != revision { return Err("treeBusy".into()); }
    let total = overview::row_count(&open);
    Ok((first..total.min(first.saturating_add(count.min(MAX_LINES_PER_CALL))))
        .map(|n| String::from_utf8_lossy(overview::row_bytes(&open,n)).into_owned()).collect())
}

fn crumbs(open: &Open, node: NodeId) -> Vec<Crumb> {
    open.doc
        .path(node)
        .into_iter()
        .map(|id| {
            let label = if open.doc.node(id).parent == NONE {
                "$".to_string()
            } else {
                key_label(open, id).unwrap_or_else(|| {
                    open.sibling_index(id).map_or_else(|| "?".to_string(), |i| i.to_string())
                })
            };
            Crumb { id, label }
        })
        .collect()
}

/// Breadcrumb from the root to `node`.
#[tauri::command]
fn node_path(doc: DocId, node: NodeId, state: State<'_, AppState>) -> Result<Vec<Crumb>, String> {
    let open = state.get(doc)?;
    open.check_node(node)?;
    Ok(crumbs(&open, node))
}

/// The node's location as JSONPath, jq, JSON Pointer and JavaScript.
#[tauri::command]
fn path_formats(doc: DocId, node: NodeId, state: State<'_, AppState>) -> Result<paths::PathFormats, String> {
    let open = state.get(doc)?;
    open.check_node(node)?;
    let segments: Vec<paths::Segment> = open
        .doc
        .path(node)
        .into_iter()
        .skip(1)
        .map(|id| match key_value(&open, id) {
            Some(key) => paths::Segment::Key(key),
            None => paths::Segment::Index(open.sibling_index(id).unwrap_or(0)),
        })
        .collect();
    Ok(paths::formats(&segments))
}

#[tauri::command]
fn node_key(doc: DocId, node: NodeId, state: State<'_, AppState>) -> Result<String, String> {
    let open = state.get(doc)?;
    open.check_node(node)?;
    if open.doc.key(node).is_some_and(|k| k.len() > MAX_EDITABLE_BYTES) {
        return Err("Key too large".into());
    }
    key_value(&open, node).ok_or_else(|| "No key".into())
}

/// Full source text of a value, for copying. Refuses very large values.
#[tauri::command]
fn node_text(doc: DocId, node: NodeId, state: State<'_, AppState>) -> Result<String, String> {
    let open = state.get(doc)?;
    open.check_node(node)?;
    let text = open.doc.text(node);
    if text.len() > MAX_EDITABLE_BYTES {
        return Err("value is too large to copy".to_string());
    }
    Ok(String::from_utf8_lossy(text).into_owned())
}

/// A node id is valid only for the revision that produced the row.
#[tauri::command]
async fn tree_edit(doc: DocId, revision: u32, op: tree_edit::TreeOp, state: State<'_, AppState>) -> Result<tree_edit::Transaction, String> {
    let open = state.get(doc)?;
    if !open.editable || open.revision != revision { return Err("treeBusy".into()); }
    let source = versions::transfer_source(&op, &state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let op = versions::prepare(op, source, &open)?;
        let plan = match op {
            tree_edit::TreeOp::Prepared(plan) => plan,
            _ => tree_edit::plan(&open.doc, &op)?,
        };
        Ok(plan.into_editor(&open.doc))
    })
        .await.map_err(|e|e.to_string())?
}

#[tauri::command]
fn node_row(doc: DocId, revision: u32, node: NodeId, state: State<'_, AppState>) -> Result<Row, String> {
    let open = state.get(doc)?;
    if open.revision != revision { return Err("treeBusy".into()); }
    open.check_node(node)?;
    Ok(make_row(&open, node, None))
}

#[tauri::command]
fn sibling_range(doc: DocId, revision: u32, first: NodeId, last: NodeId, state: State<'_, AppState>) -> Result<Vec<NodeId>, String> {
    let open = state.get(doc)?;
    if open.revision != revision { return Err("treeBusy".into()); }
    open.check_node(first)?;
    open.check_node(last)?;
    if open.doc.node(first).parent != open.doc.node(last).parent { return Err("siblingsOnly".into()); }
    let mut ids = Vec::new();
    let mut id = first.min(last);
    while id <= first.max(last) {
        if ids.len() >= 10000 { return Err("selectionLimit".into()); }
        ids.push(id);
        id = open.doc.node(id).next;
    }
    Ok(ids)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    id: NodeId,
    /// Location for display, for example `users › 12 › name`.
    path: String,
    in_key: bool,
    kind: &'static str,
    preview: String,
    line: usize,
    column: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchResult {
    /// `path` when the query was a JSONPath expression, otherwise `text`.
    mode: &'static str,
    total: usize,
    hits: Vec<Hit>,
    /// Why the JSONPath expression could not be read, for the user.
    error: Option<String>,
}

fn make_hit(open: &Open, id: NodeId, in_key: bool, offset: u32) -> Hit {
    let node = open.doc.node(id);
    let container = matches!(node.kind, Kind::Object | Kind::Array);
    let labels: Vec<String> = crumbs(open, id).into_iter().skip(1).map(|c| c.label).collect();
    let (line, byte_col) = open.lines.line_col(offset);
    Hit {
        id,
        path: if labels.is_empty() { "$".to_string() } else { labels.join(" › ") },
        in_key,
        kind: kind_name(node.kind),
        preview: if container {
            let n = open.doc.children(id).count();
            if node.kind == Kind::Array { format!("[ {n} ]") } else { format!("{{ {n} }}") }
        } else {
            clip(open.doc.text(id), MAX_PREVIEW_BYTES)
        },
        line,
        column: if open.editable { open.column16(line, byte_col) } else { byte_col as usize },
    }
}

fn member_anchor(open: &Open, id: NodeId) -> u32 {
    let node = open.doc.node(id);
    if node.key_start == NONE { node.start } else { node.key_start }
}

#[derive(Deserialize, Default)]
struct SearchOptions {
    scope: Option<String>,
    selection: Option<[usize; 2]>,
    node: Option<NodeId>,
}

impl SearchOptions {
    fn range(&self, open: &Open) -> std::ops::Range<usize> {
        if let Some([from, to]) = self.selection {
            return from..to;
        }
        if let Some(id) = self.node {
            if let Some(n) = open.doc.nodes.get(id as usize) {
                return member_anchor(open, id) as usize..n.end as usize;
            }
            return 0..0;
        }
        0..open.doc.src().len()
    }
}

/// Finds elements by text in keys and values, or by JSONPath when the query
/// starts with `$`.
#[tauri::command]
async fn search(
    doc: DocId,
    query: String,
    options: Option<SearchOptions>,
    state: State<'_, AppState>,
) -> Result<SearchResult, String> {
    let open = state.get(doc)?;
    tauri::async_runtime::spawn_blocking(move || {
        let options = options.unwrap_or_default();
        let scope = options.scope.as_deref().unwrap_or("auto");
        let query = if scope == "auto" {
            query.trim()
        } else {
            query.as_str()
        };
        if scope == "paths" { return navigation::fuzzy(&open,query); }
        if scope == "auto" && (query.starts_with(['$', '.', '/']) || query.starts_with("data.") || query.starts_with("data[")) {
            return match navigation::path_query(&open.doc, query) {
                Ok(nodes) => SearchResult {
                    mode: "path",
                    total: nodes.len(),
                    hits: nodes
                        .iter()
                        .take(MAX_SEARCH_HITS)
                        .map(|&id| make_hit(&open, id, false, member_anchor(&open, id)))
                        .collect(),
                    error: None,
                },
                Err(error) => SearchResult { mode: "path", total: 0, hits: Vec::new(), error: Some(error) },
            };
        }
        // Lower-case queries ignore case, like most editors' smart case.
        let ignore_case = !query.chars().any(|c| c.is_ascii_uppercase());
        let field = match scope {
            "keys" => jsoncore::SearchField::Keys,
            "values" => jsoncore::SearchField::Values,
            _ => jsoncore::SearchField::All,
        };
        let found = jsoncore::find_in(
            &open.doc,
            query,
            ignore_case,
            MAX_SEARCH_HITS,
            field,
            options.range(&open),
        );
        SearchResult {
            mode: "text",
            total: found.total,
            hits: found.hits.iter().map(|h| make_hit(&open, h.node, h.in_key, h.offset)).collect(),
            error: None,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The elements a JSONPath expression selects, as the text of a JSON array.
#[tauri::command]
async fn extract(doc: DocId, query: String, state: State<'_, AppState>) -> Result<String, String> {
    let open = state.get(doc)?;
    tauri::async_runtime::spawn_blocking(move || {
        let nodes = navigation::path_query(&open.doc, query.trim())?;
        let mut out = String::from("[");
        for (i, &id) in nodes.iter().enumerate() {
            out.push_str(if i == 0 { "\n  " } else { ",\n  " });
            if out.len().saturating_add(open.doc.text(id).len()) > MAX_EDITABLE_BYTES {
                return Err("tooLarge".into());
            }
            if open.doc.dialect == Dialect::Jsonl && id == 0 {
                out.push('[');
                for (i, record) in open.doc.children(0).enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&String::from_utf8_lossy(open.doc.text(record)));
                }
                out.push(']');
            } else {
                out.push_str(&String::from_utf8_lossy(open.doc.text(id)));
            }
            if out.len() > MAX_EDITABLE_BYTES {
                return Err("tooLarge".into());
            }
        }
        out.push_str(if nodes.is_empty() { "]\n" } else { "\n]\n" });
        // Re-indent nested values so the result reads as one document.
        let dialect = match open.doc.dialect {
            Dialect::Jsonl => Dialect::Json,
            other => other,
        };
        let parsed = Document::parse_as(out.into_bytes(), dialect);
        if !parsed.is_valid() {
            return Err("invalidDocument".into());
        }
        let bytes = jsoncore::format_limited(&parsed, Style::Pretty("  "), "", MAX_EDITABLE_BYTES)
            .ok_or("tooLarge")?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiffRow {
    no_eol: [bool; 2],
    insertion: Option<(NodeId, Option<NodeId>)>,
    line_insert: Option<usize>,
    /// `added`, `removed` or `changed`.
    kind: &'static str,
    /// Where the element is in the first document; absent when it was added.
    before: Option<Hit>,
    /// Where the element is in the second document; absent when it was removed.
    after: Option<Hit>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiffResult {
    lines_only: Option<&'static str>,
    revisions: (u32,u32),
    rows: Vec<DiffRow>,
    added: usize,
    removed: usize,
    changed: usize,
    ranges: Vec<(usize, usize)>,
    positional: bool,
}

/// Compares two open documents by structure: formatting and key order are
/// not differences.
#[tauri::command]
async fn compare(before: DocId, after: DocId, textual: bool, offset: usize, state: State<'_, AppState>) -> Result<DiffResult, String> {
    let a = state.get(before)?;
    let b = state.get(after)?;
    let hidden_bom = |id, open: &Open| -> Result<bool, String> {
        Ok(open.editable && open.doc.dialect == Dialect::Jsonl && state.meta(id)?.endings.bom)
    };
    let invalid_bom = hidden_bom(before, &a)? || hidden_bom(after, &b)?;
    tauri::async_runtime::spawn_blocking(move || compare_documents(&a, &b, textual, offset, invalid_bom))
        .await
        .map_err(|e| e.to_string())
}

fn compare_documents(a: &Open, b: &Open, textual: bool, offset: usize, invalid_bom: bool) -> DiffResult {
    let reason = if a.doc.dialect.source_only() || b.doc.dialect.source_only() {
        Some("source")
    } else if invalid_bom || !a.doc.is_valid() || !b.doc.is_valid() {
        Some("invalid")
    } else if a.warnings.count > 0 || b.warnings.count > 0 {
        Some("duplicates")
    } else {
        None
    };
    if textual || reason.is_some() {
        let mut result = line_diff::compare(a, b, offset);
        result.lines_only = reason;
        return result;
    }
    let diff = jsoncore::diff_page(&a.doc, &b.doc, offset, MAX_SEARCH_HITS);
    let side = |open: &Open, id: Option<NodeId>| id.map(|id| make_hit(open, id, false, member_anchor(open, id)));
    DiffResult {
        lines_only: None,
        revisions:(a.revision,b.revision),
        rows: diff
            .changes
            .iter()
            .map(|c| DiffRow {
                no_eol: [false, false],
                insertion: c.insertion,
                line_insert: None,
                kind: match c.kind {
                    jsoncore::ChangeKind::Added => "added",
                    jsoncore::ChangeKind::Removed => "removed",
                    jsoncore::ChangeKind::Changed => "changed",
                },
                before: side(a, c.a),
                after: side(b, c.b),
            })
            .collect(),
        added: diff.added,
        removed: diff.removed,
        changed: diff.changed,
        positional: false,
        ranges: vec![],
    }
}

fn session_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(SESSION_FILE))
}

/// Open tabs and unsaved text from the last run, as stored by the interface.
#[tauri::command]
async fn load_session(app: tauri::AppHandle) -> Result<session::Loaded, String> {
    let path = session_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || session::load(&path))
        .await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_session(app: tauri::AppHandle, data: String) -> Result<(), String> {
    let path = session_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || session::persist(&path, &data, &app.state::<AppState>()))
        .await.map_err(|e| e.to_string())?
}

/// File given on the command line (`json-editor file.json`), if any.
#[tauri::command]
fn initial_path() -> Option<String> {
    let arg = std::env::args().nth(1)?;
    let path = std::path::Path::new(&arg);
    path.is_file().then(|| {
        std::fs::canonicalize(path).map_or(arg.clone(), |p| p.to_string_lossy().into_owned())
    })
}

/// Native menu bar. On macOS its shortcuts win over the web view, so every
/// shortcut the interface handles is declared here as well.
#[tauri::command]
fn set_menu_language(app: tauri::AppHandle, polish: bool) -> Result<(), String> {
    let menu = build_menu(&app, polish).map_err(|e| e.to_string())?;
    app.set_menu(menu).map_err(|e| e.to_string())?;
    Ok(())
}

fn build_menu(app: &tauri::AppHandle, polish: bool) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    let tr = |en: &'static str, pl: &'static str| if polish { pl } else { en };
    let item = |id: &str, label: &str, accelerator: Option<&str>| {
        let builder = MenuItemBuilder::with_id(id, label);
        match accelerator {
            Some(keys) => builder.accelerator(keys).build(app),
            None => builder.build(app),
        }
    };
    let app_menu = SubmenuBuilder::new(app, "JSON Editor")
        .item(&item("about", tr("About JSON Editor", "O aplikacji JSON Editor"), None)?)
        .item(&item("updates", tr("Check for Updates…", "Sprawdź aktualizacje…"), None)?)
        .separator()
        .hide_with_text(tr("Hide JSON Editor", "Ukryj JSON Editor"))
        .hide_others_with_text(tr("Hide Others", "Ukryj pozostałe"))
        .show_all_with_text(tr("Show All", "Pokaż wszystkie"))
        .separator()
        .item(&item("quit", tr("Quit JSON Editor", "Zakończ JSON Editor"), Some("CmdOrCtrl+Q"))?)
        .build()?;
    let file = SubmenuBuilder::new(app, tr("File", "Plik"))
        .item(&item("new", tr("New", "Nowy"), Some("CmdOrCtrl+N"))?)
        .item(&item("open", tr("Open…", "Otwórz…"), Some("CmdOrCtrl+O"))?)
        .separator()
        .item(&item("save", tr("Save", "Zapisz"), Some("CmdOrCtrl+S"))?)
        .item(&item("saveAs", tr("Save As…", "Zapisz jako…"), Some("CmdOrCtrl+Shift+S"))?)
        .separator()
        .item(&item("close", tr("Close Tab", "Zamknij kartę"), Some("CmdOrCtrl+W"))?)
        .build()?;
    let edit = SubmenuBuilder::new(app, tr("Edit", "Edycja"))
        .undo_with_text(tr("Undo", "Cofnij"))
        .redo_with_text(tr("Redo", "Ponów"))
        .separator()
        .cut_with_text(tr("Cut", "Wytnij"))
        .copy_with_text(tr("Copy", "Kopiuj"))
        .paste_with_text(tr("Paste", "Wklej"))
        .select_all_with_text(tr("Select All", "Zaznacz wszystko"))
        .separator()
        .item(&item("format", tr("Format", "Formatuj"), Some("CmdOrCtrl+Shift+F"))?)
        .item(&item("minify", tr("Minify", "Minifikuj"), None)?)
        .item(&item("replace", tr("Find and Replace…", "Znajdź i zamień…"), Some("CmdOrCtrl+Shift+H"))?)
        .item(&item("organize", tr("Organize…", "Uporządkuj…"), Some("CmdOrCtrl+Shift+O"))?)
        .item(&item("repair", tr("Repair", "Napraw"), None)?)
        .build()?;
    let view = SubmenuBuilder::new(app, tr("View", "Widok"))
        .item(&item("goto", tr("Go to Element…", "Przejdź do elementu…"), Some("CmdOrCtrl+P"))?)
        .item(&item("compare", tr("Compare with…", "Porównaj i przywróć wersje…"), Some("CmdOrCtrl+D"))?)
        .item(&item("palette", tr("Command Palette…", "Paleta poleceń…"), Some("CmdOrCtrl+K"))?)
        .item(&item("inspect", tr("Inspect Value…", "Podgląd wartości…"), Some("CmdOrCtrl+Shift+I"))?)
        .item(&item("table", tr("Table", "Tabela"), None)?)
        .item(&item("schema", "JSON Schema", None)?)
        .item(&item("tree", tr("Toggle Tree", "Przełącz widok drzewa"), None)?)
        .item(&item("theme", tr("Switch Theme", "Zmień motyw"), None)?)
        .item(&item("language", tr("Switch Language", "Zmień język"), None)?)
        .build()?;
    let tools = SubmenuBuilder::new(app, tr("Tools", "Narzędzia"))
        .item(&item("jq", tr("jq query…", "Zapytanie jq…"), None)?)
        .item(&item("schemaGen", tr("Generate JSON Schema…", "Wygeneruj JSON Schema…"), None)?)
        .item(&item("typescript", tr("Generate TypeScript…", "Wygeneruj TypeScript…"), None)?)
        .item(&item("swift", tr("Generate Swift Codable…", "Wygeneruj Swift Codable…"), None)?)
        .separator()
        .item(&item("url", tr("Import from URL or curl…", "Import z URL lub curl…"), None)?)
        .item(&item("csv", "CSV → JSON…", None)?)
        .item(&item("yaml", "YAML → JSON…", None)?)
        .item(&item("yamlOut", "JSON → YAML…", None)?)
        .item(&item("toml", "TOML → JSON…", None)?)
        .item(&item("xml", "XML → JSON…", None)?)
        .build()?;
    let window = SubmenuBuilder::new(app, tr("Window", "Okno")).minimize_with_text(tr("Minimize", "Minimalizuj")).maximize_with_text(tr("Zoom", "Powiększ")).separator().fullscreen_with_text(tr("Full Screen", "Pełny ekran")).build()?;
    MenuBuilder::new(app).items(&[&app_menu, &file, &edit, &view, &tools, &window]).build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(AppState::default())
        .manage(navigation::Finder::default())
        .manage(updates::Updates::default())
        .setup(|app| {
            app.set_menu(build_menu(app.handle(), false)?)?;
            Ok(())
        })
        // Menu items carry the id of a command in the interface, which runs it.
        .on_menu_event(|app, event| {
            // The predefined Quit item terminates before the debounce timer
            // can save the last edits. Route ⌘Q through the window close hook.
            if event.id().0 == "quit" {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.close();
                }
            } else {
                let _ = app.emit("menu", event.id().0.clone());
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_document, paging::file_page,
            catalog::schema_catalog, catalog::use_schema,
            overview::preview_repairs, overview::miniature, overview::version_delta, versions::git_ranges,
            exchange::exchange_json, exchange::read_import, exchange::fetch_json, exchange::export_result,
            new_document,
            close_document,
            set_text,
            modes::set_dialect,
            inspect::inspect_value,
            updates::app_details,
            updates::check_update,
            updates::download_update,
            updates::install_update,
            updates::cancel_update,
            updates::reveal_update,
            updates::open_project,
            updates::open_link,
            save::save_document,
            transform,
            path_at,
            tree::tree_page,
            tree::tree_stats,
            versions::open_disk, versions::change_large,
            versions::open_git,
            versions::snapshot_text,
            tools::table,
            tools::schema_source, tools::validate_schema,
            lines,
            node_path,
            path_formats,
            node_text,
            node_key,
            set_menu_language,
            tree_edit,
            node_row,
            sibling_range,
            search,
            compare,
            list_versions,
            open_version,
            extract,
            load_session,
            save_session,
            bulk::preview_bulk,
            navigation::take_files,
            initial_path
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Opened { urls } = event {
                let queue = app.state::<navigation::Finder>();
                if let Ok(mut files) = queue.0.lock() {
                    files.extend(urls.into_iter().filter_map(|u| u.to_file_path().ok())
                        .filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()));
                }
                let _ = app.emit("files-opened", ());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_near_array_end_reuse_sparse_positions() {
        let open = Open::new(format!("[{}0]", "[1,2],".repeat(10_000)).into_bytes(), false);
        for i in [9_999, 9_000, 8_192, 10_000] {
            assert_eq!(open.sibling_index(1 + i * 3), Some(i as usize));
        }
        assert_eq!(open.array_positions.lock().unwrap()[&0].len(), 20);
    }

    #[test]
    fn clip_respects_utf8_boundaries() {
        assert_eq!(clip("abc".as_bytes(), 10), "abc");
        assert_eq!(clip("żółć".as_bytes(), 3), "ż…");
        assert_eq!(clip("東京".as_bytes(), 4), "東…");
    }

    #[test]
    fn atomic_write_replaces_and_creates() {
        let dir = std::env::temp_dir().join(format!("json-editor-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.json");
        write_atomic(&file, b"one").unwrap();
        write_atomic(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file left behind");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn data_mode_falls_back_to_lines_on_ambiguous_documents() {
        for (left, right, reason) in [
            ("1", "1 2", "invalid"),
            (r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#, "duplicates"),
        ] {
            let a = Open::new(left.as_bytes().to_vec(), true);
            let b = Open::new(right.as_bytes().to_vec(), false);
            let page = compare_documents(&a, &b, false, 0, false);
            assert_eq!(page.lines_only, Some(reason));
            assert_eq!(page.changed, 1);
            assert_eq!(page.rows[0].after.as_ref().unwrap().kind, "line");
        }
    }
}
