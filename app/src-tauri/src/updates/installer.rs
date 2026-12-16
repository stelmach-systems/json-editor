//! Install only an in-memory authenticated offer, into the current app's location.
//! No command accepts a mount path, executable path or target from the webview.
use super::{cancelled, preview_channel, Outcome, Release, Workspace};
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use tauri::Manager;

const NAME: &str = "JSON Editor.app";
const EXECUTABLE: &str = "Contents/MacOS/json-editor-app";

pub(super) fn target(app: &tauri::AppHandle) -> Outcome<PathBuf> {
    let exe = std::env::current_exe().map_err(|_| "installLocation")?;
    let home = app.path().home_dir().map_err(|_| "installLocation")?;
    for parent in [PathBuf::from("/Applications"), home.join("Applications")] {
        let bundle = parent.join(NAME);
        if bundle.join(EXECUTABLE) == exe && !bundle.is_symlink() {
            if field(&bundle, "CFBundleIdentifier")? != "com.stelmachsystems.jsoneditor"
                || field(&bundle, "CFBundleShortVersionString")?
                    != app.package_info().version.to_string()
            {
                return Err("installLocation");
            }
            return Ok(bundle);
        }
    }
    Err("installLocation")
}

fn run(cmd: &mut Command, error: &'static str) -> Outcome<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()
        .filter(|s| s.success())
        .map(|_| ())
        .ok_or(error)
}

fn field(path: &Path, key: &str) -> Outcome<String> {
    let plist =
        plist::Value::from_file(path.join("Contents/Info.plist")).map_err(|_| "invalidBundle")?;
    plist
        .as_dictionary()
        .and_then(|d| d.get(key))
        .and_then(|s| s.as_string())
        .map(str::to_owned)
        .ok_or("invalidBundle")
}

fn team(path: &Path) -> Outcome<String> {
    let info = Command::new("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(path)
        .output()
        .map_err(|_| "signature")?;
    String::from_utf8_lossy(&info.stderr)
        .lines()
        .find_map(|s| s.strip_prefix("TeamIdentifier="))
        .filter(|s| s.len() == 10 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(str::to_owned)
        .ok_or("signature")
}

fn validate(path: &Path, release: &Release, current: &Path) -> Outcome<()> {
    let extension = path.join("Contents/PlugIns/JSONPreview.appex");
    let build = field(path, "CFBundleVersion")?;
    for (bundle, id, executable) in [
        (path, release.product.clone(), "json-editor-app"),
        (
            extension.as_path(),
            format!("{}.preview", release.product),
            "JSONPreview",
        ),
    ] {
        if bundle.is_symlink()
            || field(bundle, "CFBundleIdentifier")? != id
            || field(bundle, "CFBundleShortVersionString")? != release.version
            || field(bundle, "CFBundleVersion")? != build
            || field(bundle, "CFBundleExecutable")? != executable
        {
            return Err("invalidBundle");
        }
        let binary = bundle.join("Contents/MacOS").join(executable);
        if binary.is_symlink() || !binary.is_file() {
            return Err("invalidBundle");
        }
        let mut header = [0; 8];
        std::io::Read::read_exact(
            &mut fs::File::open(binary).map_err(|_| "invalidBundle")?,
            &mut header,
        )
        .map_err(|_| "invalidBundle")?;
        // Thin, little-endian Mach-O, CPU_TYPE_ARM64. No Xcode tools required.
        if header != [0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1] {
            return Err("incompatible");
        }
    }
    run(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "--deep"])
            .arg(path),
        "signature",
    )?;
    if !preview_channel() {
        let expected = team(current)?;
        if team(path)? != expected || team(&extension)? != expected {
            return Err("signature");
        }
        run(
            Command::new("/usr/sbin/spctl")
                .args(["--assess", "--type", "execute"])
                .arg(path),
            "signature",
        )?;
    }
    Ok(())
}

fn extract(image: &Path, stage: &Path, candidate: &Path) -> Outcome<()> {
    let mount = stage.join("volume");
    fs::create_dir(&mount).map_err(|_| "storage")?;
    run(
        Command::new("/usr/bin/hdiutil")
            .args([
                "attach",
                "-readonly",
                "-nobrowse",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&mount)
            .arg(image),
        "mountFailed",
    )?;
    let app = mount.join(NAME);
    let copied = if app.is_dir() && !app.is_symlink() {
        run(
            Command::new("/usr/bin/ditto").arg(app).arg(candidate),
            "storage",
        )
    } else {
        Err("invalidBundle")
    };
    run(
        Command::new("/usr/bin/hdiutil").arg("detach").arg(&mount),
        "mountFailed",
    )?;
    copied
}

fn swap(a: &Path, b: &Path) -> Outcome<()> {
    let a = CString::new(a.as_os_str().as_bytes()).map_err(|_| "installFailed")?;
    let b = CString::new(b.as_os_str().as_bytes()).map_err(|_| "installFailed")?;
    // SAFETY: both paths are NUL-terminated and live throughout the syscall.
    // Atomic exchange on one volume leaves both names intact on failure.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 {
        Ok(())
    } else {
        Err("installFailed")
    }
}

fn replace(
    current: &Path,
    candidate: &Path,
    launch: impl FnOnce(&Path) -> Outcome<()>,
) -> Outcome<()> {
    swap(current, candidate)?;
    if launch(current).is_err() {
        swap(current, candidate).map_err(|_| "rollbackFailed")?;
        return Err("restartFailed");
    }
    Ok(())
}

pub(super) fn install(
    image: &Path,
    release: &Release,
    current: &Path,
    backups: &Path,
    stop: &AtomicBool,
    launch: impl FnOnce(&Path) -> Outcome<()>,
) -> Outcome<()> {
    let parent = current.parent().ok_or("installLocation")?;
    let stage = Workspace::new(parent).map_err(|_| "installLocation")?;
    let copy = stage.0.join("verified.dmg");
    let candidate = stage.0.join(NAME);
    // Verify a private copy immediately before mounting, even after Reveal in Finder.
    if image.is_symlink()
        || !image.is_file()
        || fs::metadata(image).map_err(|_| "storage")?.len() != release.size
    {
        return Err("signature");
    }
    fs::copy(image, &copy).map_err(|_| "storage")?;
    release.verify(&copy, stop)?;
    cancelled(stop)?;
    extract(&copy, &stage.0, &candidate)?;
    validate(&candidate, release, current)?;
    cancelled(stop)?;

    fs::create_dir_all(backups).map_err(|_| "storage")?;
    let temp = Workspace::new(backups)?;
    let zip = temp.0.join("previous.zip");
    run(
        Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(current)
            .arg(&zip),
        "storage",
    )?;
    run(
        Command::new("/usr/bin/unzip").arg("-tq").arg(&zip),
        "storage",
    )?;
    fs::rename(zip, backups.join("JSON-Editor-previous.zip")).map_err(|_| "storage")?;
    cancelled(stop)?;
    let result = replace(current, &candidate, launch);
    if result == Err("rollbackFailed") {
        // Leave the previous bundle recoverable even on a second filesystem error.
        std::mem::forget(stage);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_launch_restores_the_original_bundle() {
        let root = Workspace::new(&std::env::temp_dir()).unwrap();
        let a = root.0.join(NAME);
        let b = root.0.join("new");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("original"), b"one").unwrap();
        fs::write(b.join("updated"), b"two").unwrap();
        assert_eq!(
            replace(&a, &b, |p| {
                assert!(p.join("updated").is_file());
                Err("openFailed")
            }),
            Err("restartFailed")
        );
        assert!(a.join("original").is_file());
        assert!(b.join("updated").is_file());
        replace(&a, &b, |_| Ok(())).unwrap();
        assert!(a.join("updated").is_file());
        assert!(b.join("original").is_file());
    }

    #[test]
    fn missing_candidate_never_moves_the_original() {
        let root = Workspace::new(&std::env::temp_dir()).unwrap();
        let a = root.0.join(NAME);
        fs::create_dir(&a).unwrap();
        assert_eq!(
            replace(&a, &root.0.join("missing"), |_| panic!()),
            Err("installFailed")
        );
        assert!(a.is_dir());
    }
}
