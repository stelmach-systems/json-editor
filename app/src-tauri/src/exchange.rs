//! User-triggered imports and jq. No shell, inherited credentials or curl configuration.
use super::*;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

const LIMIT: usize = 10 * 1024 * 1024;

fn bounded(mut reader: impl Read, max: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    (&mut reader)
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > max {
        return Err("tooLarge".into());
    }
    Ok(bytes)
}

fn run(mut cmd: Command, input: Vec<u8>, seconds: u64) -> Result<String, String> {
    let mut child = cmd
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().unwrap();
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let stdout = std::thread::spawn(move || bounded(out, LIMIT));
    let stderr = std::thread::spawn(move || bounded(err, 16384));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed() < Duration::from_secs(seconds) => {
                std::thread::sleep(Duration::from_millis(15))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timedOut".into());
            }
        }
    };
    let _ = writer.join();
    let bytes = stdout.join().map_err(poisoned)??;
    let message = stderr.join().map_err(poisoned)??;
    if !status.success() {
        return Err(String::from_utf8_lossy(&message).into_owned());
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn jq(input: Vec<u8>, query: &str) -> Result<String, String> {
    if query.len() > 32768 {
        return Err("tooLarge".into());
    }
    // A long-running filter must not start another worker for each keystroke.
    static GENERATION: AtomicU32 = AtomicU32::new(0);
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let _guard = SERIAL.lock().map_err(poisoned)?;
    if generation != GENERATION.load(Ordering::SeqCst) {
        return Err("timedOut".into());
    }
    let mut cmd = Command::new("/usr/bin/jq");
    cmd.args(["-L", "/dev/null", "-Mc"])
        .arg(format!("({query}\n)"));
    let raw = run(cmd, input, 3)?;
    let rows = raw.trim();
    let text = if rows.is_empty() {
        "[]".into()
    } else if rows.contains('\n') {
        format!("[{}]", rows.replace('\n', ","))
    } else {
        rows.into()
    };
    if text.len() > LIMIT {
        return Err("tooLarge".into());
    }
    if !Document::parse(text.as_bytes()).is_valid() {
        return Err("invalidDocument".into());
    }
    Ok(text)
}

#[tauri::command]
pub async fn exchange_json(
    doc: DocId,
    query: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let open = state.get(doc)?;
    tauri::async_runtime::spawn_blocking(move || {
        if open.doc.src().len() > LIMIT {
            return Err("tooLarge".into());
        }
        let input = modes::schema_input(&open.doc)?;
        if let Some(q) = query {
            jq(input, &q)
        } else {
            String::from_utf8(input).map_err(|e| e.to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(super) fn get(url: &str, headers: &[String], follow: bool) -> Result<String, String> {
    let parsed = tauri::Url::parse(url).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.host().is_none()
    {
        return Err("invalidUrl".into());
    }
    if headers.len() > 48 || !headers.is_empty() && (parsed.scheme() != "https" || follow) {
        return Err("invalidUrl".into());
    }
    for line in headers {
        let (key, _) = line.split_once(':').ok_or("invalidUrl")?;
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || matches!(
                key.to_ascii_lowercase().as_str(),
                "host"
                    | "content-length"
                    | "transfer-encoding"
                    | "connection"
                    | "proxy-authorization"
            )
            || line.len() > 8192
            || line.chars().any(char::is_control)
        {
            return Err("invalidUrl".into());
        }
    }
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--globoff",
        "--proto",
        "=http,https",
        "--connect-timeout",
        "5",
        "--max-time",
        "14",
        "--max-filesize",
        "10485760",
        "--url",
        parsed.as_str(),
    ]);
    if follow {
        cmd.args(["--location", "--max-redirs", "4", "--proto-redir", "=https"]);
    }
    if !headers.is_empty() {
        cmd.args(["--header", "@-"]);
    }
    run(cmd, headers.join("\n").into_bytes(), 15)
}
#[tauri::command]
pub async fn fetch_json(url: String, headers: Vec<String>, follow: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let text = get(&url, &headers, follow)?;
        if !Document::parse(text.as_bytes()).is_valid() {
            return Err("invalidDocument".into());
        }
        Ok(text)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn read_import(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let bytes = bounded(file, LIMIT)?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn export_result(path: String, text: String) -> Result<(), String> {
    if text.len() > LIMIT {
        return Err("tooLarge".into());
    }
    write_atomic(std::path::Path::new(&path), text.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_and_local_urls() {
        for (addr, header, follow) in [
            ("http://example.org", "Accept: text/plain", false),
            ("https://example.org", "X-Test: a\nb", false),
            ("https://example.org", "Host: localhost", false),
            ("https://example.org", "Accept: application/json", true),
        ] {
            assert_eq!(
                get(addr, &[header.into()], follow).unwrap_err(),
                "invalidUrl"
            );
        }
        assert_eq!(bounded(&b"abc"[..], 2).unwrap_err(), "tooLarge");
        for u in [
            "file:///etc/hosts",
            "ftp://example.org",
            "https://user:pass@example.org",
        ] {
            assert_eq!(get(u, &[], false).unwrap_err(), "invalidUrl");
        }
    }
    #[test]
    #[cfg(target_os = "macos")]
    fn stream_to_document() {
        assert_eq!(jq(b"[1,2]".to_vec(), ".[] | . + 1").unwrap(), "[2,3]");
        assert_eq!(jq(b"{}".to_vec(), "empty").unwrap(), "[]");
        assert_eq!(jq(b"{}".to_vec(), "env").unwrap(), "{}");
        assert!(jq(b"{}".to_vec(), "-f").is_err());
    }
}
