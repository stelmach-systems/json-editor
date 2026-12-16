//! Manual update checks only. The webview never supplies a URL, a digest or a
//! destination. A signed manifest binds the version and platform to the DMG.
use super::*;
mod installer;
use base64::{engine::general_purpose::STANDARD, Engine};
use semver::Version;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{atomic::AtomicBool, Mutex};

const PUBLIC_KEY: &str = match option_env!("JSON_EDITOR_UPDATE_PUBKEY") {
    Some(key) => key,
    None => "",
};
const MAX_DMG: u64 = 256 * 1024 * 1024;
type Outcome<T> = Result<T, &'static str>;

fn channel(raw: &str) -> Option<&str> {
    let (owner, name) = raw.split_once('/')?;
    if owner.is_empty()
        || matches!(name, "" | "." | "..")
        || !owner
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return None;
    }
    Some(raw)
}

fn repo() -> Option<&'static str> {
    option_env!("JSON_EDITOR_RELEASE_REPO").and_then(channel)
}

const PROJECT: &str = "https://github.com/stelmach-systems/json-editor";
const SOURCE_CONFIG: &str = "https://raw.githubusercontent.com/stelmach-systems/json-editor/main/app/src-tauri/tauri.conf.json";

// Only an unconfigured source build may use the informational version check.
// Never fall back to unsigned metadata after a release check fails.
fn source_build() -> bool {
    option_env!("JSON_EDITOR_RELEASE_REPO").is_none() && PUBLIC_KEY.is_empty()
}

fn preview_channel() -> bool {
    option_env!("JSON_EDITOR_PREVIEW") == Some("1")
}

#[derive(Serialize)]
pub struct About {
    version: String,
    build: String,
    project: &'static str,
    #[serde(rename = "sourceBuild")]
    source_build: bool,
    preview: bool,
    verified: Option<Release>,
    author: &'static str,
    license: &'static str,
}

fn packaged_build() -> Option<String> {
    // Packaged executables live under Contents/MacOS. The runtime Tauri
    // config can omit packaging-only fields, including bundleVersion.
    let exe = std::env::current_exe().ok()?;
    let contents = exe.parent()?.parent()?;
    let plist = plist::Value::from_file(contents.join("Info.plist")).ok()?;
    Some(
        plist
            .as_dictionary()?
            .get("CFBundleVersion")?
            .as_string()?
            .to_string(),
    )
}

fn parse_build(value: &str) -> Option<u32> {
    value
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == value)
}

fn config_build(config: &serde_json::Value) -> Option<u32> {
    parse_build(config.pointer("/bundle/macOS/bundleVersion")?.as_str()?)
}

// In development there is no Info.plist and Tauri may omit packaging metadata.
fn configured_build() -> Option<u32> {
    config_build(&serde_json::from_slice(include_bytes!("../tauri.conf.json")).ok()?)
}

fn installed_build() -> Option<u32> {
    match packaged_build() {
        Some(build) => parse_build(&build),
        None => configured_build(),
    }
}

#[tauri::command]
pub fn app_details(app: tauri::AppHandle) -> About {
    let version = app.package_info().version.to_string();
    About {
        build: installed_build()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into()),
        version,
        project: PROJECT,
        source_build: source_build(),
        preview: preview_channel(),
        verified: app
            .state::<Updates>()
            .verified
            .lock()
            .ok()
            .and_then(|v| v.as_ref().map(|(_, r)| r.clone())),
        author: env!("CARGO_PKG_AUTHORS"),
        license: env!("CARGO_PKG_LICENSE"),
    }
}

fn open(args: &[&std::ffi::OsStr]) -> Outcome<()> {
    Command::new("/usr/bin/open")
        .args(args)
        .status()
        .ok()
        .filter(|s| s.success())
        .map(|_| ())
        .ok_or("openFailed")
}

#[tauri::command]
pub fn open_link(url: String) -> Outcome<()> {
    let checked = tauri::Url::parse(&url).map_err(|_| "openFailed")?;
    if !matches!(checked.scheme(), "http" | "https")
        || !checked.has_host()
        || !checked.username().is_empty()
        || checked.password().is_some()
    {
        return Err("openFailed");
    }
    open(&[checked.as_str().as_ref()])
}

#[tauri::command]
pub fn open_project() -> Outcome<()> {
    open(&[PROJECT.as_ref()])
}

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    product: String,
    version: String,
    target: String,
    min_macos: String,
    published: String,
    notes: String,
    size: u64,
    sha256: String,
}

impl Release {
    fn compatible(&self, current: &Version, os: &Version) -> Outcome<bool> {
        let v = Version::parse(&self.version).map_err(|_| "invalidRelease")?;
        let min = Version::parse(&self.min_macos).map_err(|_| "invalidRelease")?;
        if self.product != "com.stelmachsystems.jsoneditor"
            || self.target != "darwin-aarch64"
            || &min > os
            || !v.pre.is_empty()
            || !v.build.is_empty()
        {
            return Err("incompatible");
        }
        if !(1..=MAX_DMG).contains(&self.size)
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || self.notes.len() > 32768
            || self.published.len() != 10
        {
            return Err("invalidRelease");
        }
        Ok(&v > current)
    }

    fn name(&self) -> String {
        format!("JSON-Editor-{}-arm64.dmg", self.version)
    }
    fn verify(&self, path: &Path, stop: &AtomicBool) -> Outcome<()> {
        let mut file = fs::File::open(path).map_err(|_| "storage")?;
        if file.metadata().map_err(|_| "storage")?.len() != self.size {
            return Err("signature");
        }
        let mut hasher = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            cancelled(stop)?;
            let n = file.read(&mut buf).map_err(|_| "storage")?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        if !self
            .sha256
            .eq_ignore_ascii_case(&save::hex_digest(&hasher.finalize()))
        {
            return Err("signature");
        }
        Ok(())
    }
}

struct Workspace(PathBuf);
impl Workspace {
    fn new(root: &Path) -> Outcome<Self> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "storage")?
            .as_nanos();
        let dir = root.join(format!(".check-{}-{stamp}", std::process::id()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|_| "storage")?;
        Ok(Self(dir))
    }

    fn authenticate(&self, key: &str) -> Outcome<Release> {
        if key.is_empty() {
            return Err("noKey");
        }
        let raw = fs::read(self.0.join("manifest")).map_err(|_| "storage")?;
        let signed: Envelope = serde_json::from_slice(&raw).map_err(|_| "invalidRelease")?;
        let data = STANDARD.decode(signed.payload).map_err(|_| "signature")?;
        let sig = STANDARD.decode(signed.signature).map_err(|_| "signature")?;
        for (name, content) in [
            ("key.pem", key.as_bytes()),
            ("payload", &data),
            ("signature", &sig),
        ] {
            fs::write(self.0.join(name), content).map_err(|_| "storage")?;
        }
        let status = Command::new("/usr/bin/openssl")
            .current_dir(&self.0)
            .args([
                "dgst",
                "-sha256",
                "-verify",
                "key.pem",
                "-signature",
                "signature",
                "payload",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "signature")?;
        if !status.success() {
            return Err("signature");
        }
        serde_json::from_slice(&data).map_err(|_| "invalidRelease")
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cancelled(stop: &AtomicBool) -> Outcome<()> {
    if stop.load(Ordering::Acquire) {
        Err("cancelled")
    } else {
        Ok(())
    }
}

fn fetch(asset: &str, dest: &Path, limit: u64, stop: &AtomicBool) -> Outcome<()> {
    cancelled(stop)?;
    let repo = repo().ok_or("unavailable")?;
    // GitHub excludes pre-releases from /latest. The preview channel hosts
    // an identical signed manifest on main. DMGs always come from versioned tags.
    let url = if preview_channel() && asset == "latest/download/latest-macos.json" {
        format!("https://raw.githubusercontent.com/{repo}/main/releases/preview/latest-macos.json")
    } else {
        format!("https://github.com/{repo}/releases/{asset}")
    };
    fetch_https(
        &url,
        dest,
        limit,
        stop,
        if asset.starts_with("latest/") {
            "18"
        } else {
            "300"
        },
    )
}

fn fetch_https(
    url: &str,
    dest: &Path,
    limit: u64,
    stop: &AtomicBool,
    timeout: &str,
) -> Outcome<()> {
    cancelled(stop)?;
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--silent",
            "--fail",
            "--write-out",
            "%{http_code}",
            "--location",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "8",
            "--max-time",
            timeout,
            "--max-filesize",
            &limit.to_string(),
            "--output",
        ])
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "network")?;
    loop {
        if stop.load(Ordering::Acquire) || fs::metadata(dest).is_ok_and(|m| m.len() > limit) {
            let _ = child.kill();
            let _ = child.wait();
            cancelled(stop)?;
            return Err("invalidRelease");
        }
        match child.try_wait().map_err(|_| "network")? {
            None => std::thread::sleep(std::time::Duration::from_millis(75)),
            Some(s) => {
                // macOS curl can return either 22 or 56 for a 404 with --fail.
                // Its stdout contains only the final three-digit HTTP status.
                let mut status = String::new();
                if let Some(mut out) = child.stdout.take() {
                    out.read_to_string(&mut status).map_err(|_| "network")?;
                }
                if fs::metadata(dest).is_ok_and(|m| m.len() > limit) {
                    return Err("invalidRelease");
                }
                return response(status.trim(), s.code());
            }
        }
    }
}

fn response(http: &str, code: Option<i32>) -> Outcome<()> {
    match (http, code) {
        ("200", Some(0)) => Ok(()),
        ("401" | "403" | "404" | "410", _) => Err("unavailable"),
        (_, Some(23)) => Err("storage"),
        (_, Some(63)) => Err("invalidRelease"),
        _ => Err("network"),
    }
}

fn macos() -> Outcome<Version> {
    let output = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .map_err(|_| "incompatible")?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut version = text.trim().to_owned();
    if version.matches('.').count() == 1 {
        version.push_str(".0");
    }
    Version::parse(&version).map_err(|_| "incompatible")
}

#[derive(Default)]
pub struct Updates {
    active: Mutex<Option<Arc<AtomicBool>>>,
    offer: Mutex<Option<Release>>,
    verified: Mutex<Option<(PathBuf, Release)>>,
}
impl Updates {
    fn run<T>(&self, work: impl FnOnce(&AtomicBool) -> Outcome<T>) -> Outcome<T> {
        let flag = Arc::new(AtomicBool::new(false));
        {
            let mut active = self.active.lock().map_err(|_| "busy")?;
            if active.is_some() {
                return Err("busy");
            }
            *active = Some(flag.clone());
        }
        let result = work(&flag);
        *self.active.lock().map_err(|_| "busy")? = None;
        result
    }

    fn check(
        &self,
        root: &Path,
        current: &Version,
        os: &Version,
        key: &str,
        transport: Transport,
    ) -> Outcome<Option<Release>> {
        self.run(|stop| {
            *self.offer.lock().map_err(|_| "busy")? = None;
            *self.verified.lock().map_err(|_| "busy")? = None;
            if key.trim().is_empty() {
                return Err("noKey");
            }
            let dir = Workspace::new(root)?;
            transport(
                "latest/download/latest-macos.json",
                &dir.0.join("manifest"),
                96 * 1024,
                stop,
            )?;
            let release = dir.authenticate(key)?;
            cancelled(stop)?;
            if !release.compatible(current, os)? {
                return Ok(None);
            }
            *self.offer.lock().map_err(|_| "busy")? = Some(release.clone());
            Ok(Some(release))
        })
    }

    fn download(&self, root: &Path, version: &str, transport: Transport) -> Outcome<()> {
        self.run(|stop| {
            let release = self
                .offer
                .lock()
                .map_err(|_| "busy")?
                .clone()
                .filter(|r| r.version == version)
                .ok_or("unavailable")?;
            let dir = Workspace::new(root)?;
            let temp = dir.0.join("download.part");
            let path = root.join(release.name());
            transport(
                &format!("download/v{}/{}", version, release.name()),
                &temp,
                release.size,
                stop,
            )?;
            release.verify(&temp, stop)?;
            cancelled(stop)?;
            fs::rename(&temp, &path).map_err(|_| "storage")?;
            *self.verified.lock().map_err(|_| "busy")? = Some((path, release));
            Ok(())
        })
    }
}
type Transport = fn(&str, &Path, u64, &AtomicBool) -> Outcome<()>;

fn root(app: &tauri::AppHandle) -> Outcome<PathBuf> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|_| "storage")?
        .join("Updates");
    fs::create_dir_all(&dir).map_err(|_| "storage")?;
    Ok(dir)
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub enum SourceComparison {
    Newer,
    Current,
    Ahead,
}

#[derive(Serialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateCheck {
    Source {
        version: String,
        build: String,
        comparison: SourceComparison,
    },
    Binary {
        release: Option<Release>,
    },
}

fn source_version(data: &[u8], current: &Version, installed: u32) -> Outcome<UpdateCheck> {
    let config: serde_json::Value = serde_json::from_slice(data).map_err(|_| "invalidSource")?;
    let version = Version::parse(config["version"].as_str().ok_or("invalidSource")?)
        .map_err(|_| "invalidSource")?;
    let build = config_build(&config).ok_or("invalidSource")?;
    if config["identifier"] != "com.stelmachsystems.jsoneditor"
        || !version.pre.is_empty()
        || !version.build.is_empty()
    {
        return Err("invalidSource");
    }
    let comparison = match (&version, build).cmp(&(current, installed)) {
        std::cmp::Ordering::Greater => SourceComparison::Newer,
        std::cmp::Ordering::Equal => SourceComparison::Current,
        std::cmp::Ordering::Less => SourceComparison::Ahead,
    };
    Ok(UpdateCheck::Source {
        version: version.to_string(),
        build: build.to_string(),
        comparison,
    })
}

fn check_source(
    root: &Path,
    current: &Version,
    installed: u32,
    stop: &AtomicBool,
) -> Outcome<UpdateCheck> {
    let dir = Workspace::new(root)?;
    let config = dir.0.join("source.json");
    fetch_https(SOURCE_CONFIG, &config, 64 * 1024, stop, "18").map_err(|error| match error {
        "unavailable" | "invalidRelease" => "invalidSource",
        other => other,
    })?;
    cancelled(stop)?;
    source_version(
        &fs::read(config).map_err(|_| "storage")?,
        current,
        installed,
    )
}

#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Outcome<UpdateCheck> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Updates>();
        let current = &app.package_info().version;
        let dir = root(&app)?;
        if source_build() {
            let build = installed_build().ok_or("invalidBuild")?;
            return state.run(|stop| check_source(&dir, current, build, stop));
        }
        let release = state.check(&dir, current, &macos()?, PUBLIC_KEY, fetch)?;
        Ok(UpdateCheck::Binary { release })
    })
    .await
    .map_err(|_| "unavailable")?
}

#[tauri::command]
pub async fn download_update(app: tauri::AppHandle, version: String) -> Outcome<()> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Updates>()
            .download(&root(&app)?, &version, fetch)
    })
    .await
    .map_err(|_| "unavailable")?
}

#[tauri::command]
pub fn cancel_update(state: State<'_, Updates>) {
    if let Ok(active) = state.active.lock() {
        if let Some(flag) = active.as_ref() {
            flag.store(true, Ordering::Release);
        }
    }
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle, version: String) -> Outcome<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Updates>();
        state.run(|stop| {
            let (path, release) = state
                .verified
                .lock()
                .map_err(|_| "busy")?
                .clone()
                .filter(|(_, r)| r.version == version)
                .ok_or("unavailable")?;
            if PUBLIC_KEY.is_empty()
                || !release.compatible(&app.package_info().version, &macos()?)?
            {
                return Err("incompatible");
            }
            let target = installer::target(&app)?;
            let backups = app
                .path()
                .app_data_dir()
                .map_err(|_| "storage")?
                .join("Rollback");
            installer::install(&path, &release, &target, &backups, stop, |bundle| {
                open(&["-n".as_ref(), bundle.as_os_str()])
            })?;
            app.exit(0);
            Ok(())
        })
    })
    .await
    .map_err(|_| "installFailed")?
}

#[tauri::command]
pub async fn reveal_update(app: tauri::AppHandle) -> Outcome<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let (path, release) = app
            .state::<Updates>()
            .verified
            .lock()
            .map_err(|_| "busy")?
            .clone()
            .ok_or("unavailable")?;
        release.verify(&path, &AtomicBool::new(false))?;
        open(&["-R".as_ref(), path.as_os_str()])
    })
    .await
    .map_err(|_| "openFailed")?
}

#[cfg(test)]
mod tests {
    use super::*;
    fn local(asset: &str, dest: &Path, limit: u64, stop: &AtomicBool) -> Outcome<()> {
        cancelled(stop)?;
        let name = asset.rsplit('/').next().unwrap();
        let file = dest
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("assets")
            .join(name);
        let n = fs::copy(file, dest).map_err(|_| "unavailable")?;
        assert!(n <= limit);
        Ok(())
    }

    // Explicit, opt-in check of a real publisher-signed DMG. Never opens an
    // app or changes /Applications. Use the same key and repo as the app.
    #[test]
    #[ignore = "requires a signed preview and macOS disk images"]
    fn preview_install_smoke() {
        assert!(preview_channel() && !PUBLIC_KEY.is_empty());
        let temp = Workspace::new(&std::env::temp_dir()).unwrap();
        let state = Updates::default();
        let transport: Transport =
            if let Some(folder) = std::env::var_os("JSON_EDITOR_TEST_RELEASE") {
                let assets = temp.0.join("assets");
                std::os::unix::fs::symlink(folder, assets).unwrap();
                local
            } else {
                fetch
            };
        let current = Version::new(0, 1, 3);
        let release = state
            .check(&temp.0, &current, &macos().unwrap(), PUBLIC_KEY, transport)
            .unwrap()
            .expect("expected newer release");
        assert_eq!(release.version, env!("CARGO_PKG_VERSION"));
        state
            .download(&temp.0, &release.version, transport)
            .unwrap();
        let image = temp.0.join(release.name());
        let target = temp.0.join("JSON Editor.app");
        let backups = temp.0.join("Rollback");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("old"), b"previous").unwrap();
        let stop = AtomicBool::new(false);
        let install = |launch: fn(&Path) -> Outcome<()>| {
            installer::install(&image, &release, &target, &backups, &stop, launch)
        };
        assert_eq!(install(|_| Err("openFailed")), Err("restartFailed"));
        assert!(target.join("old").is_file());
        assert!(backups.join("JSON-Editor-previous.zip").is_file());
        install(|p| {
            assert!(p.join("Contents/MacOS/json-editor-app").is_file());
            assert!(p.join("Contents/PlugIns/JSONPreview.appex").is_dir());
            Ok(())
        })
        .unwrap();
        assert!(!target.join("old").exists());
        fs::write(image.as_path(), b"broken").unwrap();
        assert_eq!(install(|_| panic!("tampered DMG")), Err("signature"));
    }

    #[test]
    fn signed_update_round_trip() {
        let temp = Workspace::new(&std::env::temp_dir()).unwrap();
        let assets = temp.0.join("assets");
        fs::create_dir(&assets).unwrap();
        let run = |args: &[&str]| {
            let out = Command::new("/usr/bin/openssl")
                .args(args)
                .current_dir(&assets)
                .output()
                .unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap()
        };
        run(&["genrsa", "-out", "qa.pem", "2048"]);
        let key = run(&["rsa", "-in", "qa.pem", "-pubout"]);
        let name = "JSON-Editor-1.10.0-arm64.dmg";
        fs::write(assets.join(name), b"test disk").unwrap();
        fs::write(assets.join("notes"), "Zażółć").unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/sign-update.py");
        assert!(Command::new("python3")
            .arg(script)
            .args([name, "--key", "qa.pem", "--notes", "notes"])
            .current_dir(&assets)
            .output()
            .unwrap()
            .status
            .success());

        let state = Updates::default();
        let check = |version, os| {
            state.check(
                &temp.0,
                &Version::new(1, version, 0),
                &Version::new(os, 0, 0),
                &key,
                local,
            )
        };
        assert!(check(10, 15).unwrap().is_none());
        assert!(check(11, 15).unwrap().is_none());
        assert_eq!(check(9, 14).unwrap_err(), "incompatible");
        let release = check(9, 15).unwrap().unwrap();
        assert_eq!(release.notes, "Zażółć");
        assert!(!temp.0.join(name).exists());
        assert_eq!(
            state.download(&temp.0, "1.9.0", local).unwrap_err(),
            "unavailable"
        );
        let cancel = |_: &str, dest: &Path, _: u64, flag: &AtomicBool| {
            fs::write(dest, b"test disk").unwrap();
            flag.store(true, Ordering::Release);
            Ok(())
        };
        assert_eq!(
            state.download(&temp.0, "1.10.0", cancel).unwrap_err(),
            "cancelled"
        );
        assert!(!temp.0.join(name).exists());
        fs::write(assets.join(name), b"tampered!").unwrap();
        assert_eq!(
            state.download(&temp.0, "1.10.0", local).unwrap_err(),
            "signature"
        );
        assert!(!temp.0.join(name).exists());
        fs::write(assets.join(name), b"test disk").unwrap();
        state.download(&temp.0, "1.10.0", local).unwrap();
        assert_eq!(fs::read(temp.0.join(name)).unwrap(), b"test disk");
        let manifest = assets.join("latest-macos.json");
        let mut envelope: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        envelope["signature"] = serde_json::json!("AAAA");
        fs::write(manifest, serde_json::to_vec(&envelope).unwrap()).unwrap();
        assert_eq!(check(9, 15).unwrap_err(), "signature");
        assert_eq!(
            state.download(&temp.0, "1.10.0", local).unwrap_err(),
            "unavailable"
        );
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
    }

    fn config(version: &str, build: &str) -> serde_json::Value {
        serde_json::json!({
            "identifier": "com.stelmachsystems.jsoneditor",
            "version": version,
            "bundle": { "macOS": { "bundleVersion": build } }
        })
    }

    #[test]
    fn source_version_takes_priority_over_build_and_never_offers_a_package() {
        let bytes = serde_json::to_vec(&config("0.10.0", "10")).unwrap();
        for (minor, build, expected) in [
            (9, 99, "newer"),
            (10, 9, "newer"),
            (10, 10, "current"),
            (10, 11, "ahead"),
            (11, 1, "ahead"),
        ] {
            let check = source_version(&bytes, &Version::new(0, minor, 0), build).unwrap();
            assert_eq!(
                serde_json::to_value(check).unwrap(),
                serde_json::json!({"kind":"source", "version":"0.10.0", "build":"10", "comparison":expected})
            );
        }
    }

    #[test]
    fn source_check_rejects_malformed_metadata() {
        let current = Version::new(0, 1, 0);
        let mut wrong_product = config("0.1.0", "2");
        wrong_product["identifier"] = "other".into();
        let mut missing_build = config("0.1.0", "2");
        missing_build["bundle"] = serde_json::Value::Null;
        for data in [
            wrong_product,
            missing_build,
            config("x", "2"),
            config("1.0.0-rc.1", "2"),
            config("1.0.0+build", "2"),
            config("1.0.0", "-1"),
            config("1.0.0", "2.5"),
            config("1.0.0", "4294967296"),
            config("1.0.0", "0"),
        ] {
            assert_eq!(
                source_version(&serde_json::to_vec(&data).unwrap(), &current, 2).unwrap_err(),
                "invalidSource"
            );
        }
        assert_eq!(
            source_version(b"<html>Not found</html>", &current, 2).unwrap_err(),
            "invalidSource"
        );
    }

    #[test]
    fn source_check_matches_this_checkout() {
        let check = source_version(
            include_bytes!("../tauri.conf.json"),
            &Version::parse(env!("CARGO_PKG_VERSION")).unwrap(),
            configured_build().unwrap(),
        )
        .unwrap();
        assert!(matches!(
            check,
            UpdateCheck::Source {
                comparison: SourceComparison::Current,
                ..
            }
        ));
    }

    #[test]
    fn source_check_honours_cancellation_and_removes_temporary_files() {
        let temp = Workspace::new(&std::env::temp_dir()).unwrap();
        let err =
            check_source(&temp.0, &Version::new(0, 1, 0), 2, &AtomicBool::new(true)).unwrap_err();
        assert_eq!(err, "cancelled");
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    #[test]
    fn http_status_wins_over_curl_exit_code() {
        for code in [22, 56] {
            assert_eq!(response("404", Some(code)), Err("unavailable"));
        }
        assert_eq!(response("000", Some(6)), Err("network"));
        assert_eq!(response("200", Some(56)), Err("network"));
        assert_eq!(response("200", Some(0)), Ok(()));
    }

    #[test]
    fn channel_is_a_repository_not_an_arbitrary_url() {
        assert_eq!(
            channel("owner/json-editor.releases"),
            Some("owner/json-editor.releases")
        );
        for invalid in [
            "/repo",
            "a/",
            "a/b/c",
            "a/..",
            "x/y#z",
            "x/y?a",
            "a/ b",
            "https://x/y",
        ] {
            assert!(channel(invalid).is_none());
        }
    }

    #[test]
    fn missing_key_does_not_send_a_request() {
        let state = Updates::default();
        let dir = Workspace::new(&std::env::temp_dir()).unwrap();
        let v = Version::new(1, 0, 0);
        let never = |_: &str, _: &Path, _: u64, _: &AtomicBool| panic!("network request");
        assert_eq!(state.check(&dir.0, &v, &v, "", never).unwrap_err(), "noKey");
    }

    #[test]
    fn unavailable_channel_and_cancellation() {
        let state = Updates::default();
        let dir = Workspace::new(&std::env::temp_dir()).unwrap();
        let v = Version::new(1, 0, 0);
        assert_eq!(
            state.check(&dir.0, &v, &v, "test", local).unwrap_err(),
            "unavailable"
        );
        assert_eq!(
            state.run(|stop| {
                assert_eq!(state.run(|_| Ok(())).unwrap_err(), "busy");
                state
                    .active
                    .lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .store(true, Ordering::Release);
                cancelled(stop)
            }),
            Err("cancelled")
        );
        assert!(state.run(cancelled).is_ok());
    }
}
