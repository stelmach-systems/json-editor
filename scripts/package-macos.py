"""Package an app with its embedded preview. Only --distribution submits it to Apple."""
import argparse
import os
from pathlib import Path
import plistlib
import re
import subprocess
import tempfile
import sys

sys.dont_write_bytecode = True
from release_macos import (DEFAULT_PROFILE, PRIVATE, init_key, notarize, preflight, check_published,
                           verify_manifest, verify_signature, check_key, configured_public)


def run(*args):
    subprocess.run(args, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Check credentials and public channel, without building or uploading")
    mode.add_argument("--check-published", action="store_true", help="Download and verify the published release without installing it")
    mode.add_argument("--init-key", action="store_true", help="Create a new local update signing key pair without overwriting existing files")
    mode.add_argument("--preview", action="store_true", help="Build an ad hoc development preview with a signed GitHub update manifest")
    mode.add_argument("--distribution", action="store_true", help="Build and sign with Developer ID, notarize via Apple and sign the update manifest")
    parser.add_argument("--notes", type=Path)
    parser.add_argument("--key", type=Path)
    parser.add_argument("--profile", help="Keychain profile for notarytool")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    bundle = root / "target/release/bundle"
    app = bundle / "macos/JSON Editor.app"
    if args.check_published:
        import json
        version = json.loads((root / "app/src-tauri/tauri.conf.json").read_text())["version"]
        check_published(version)
        return
    if args.init_key:
        if args.key or args.notes or args.profile or os.getenv("UPDATE_PRIVATE_KEY_PATH") or os.getenv("JSON_EDITOR_UPDATE_PUBKEY"):
            parser.error("Use --init-key only with an unconfigured signing key")
        print("Public key:", init_key())
        return
    if args.preview and args.profile:
        parser.error("--preview does not use a notary profile")
    if args.check or args.distribution or args.preview:
        args.key = args.key or Path(os.getenv("UPDATE_PRIVATE_KEY_PATH", str(PRIVATE)))
        args.profile = args.profile or os.getenv("NOTARY_PROFILE", DEFAULT_PROFILE)
        if args.preview:
            config = {"JSON_EDITOR_UPDATE_PUBKEY": check_key(args.key, configured_public()),
                      "JSON_EDITOR_RELEASE_REPO": "stelmach-systems/json-editor",
                      "JSON_EDITOR_PREVIEW": "1"}
        else:
            config, team = preflight(args.key, args.profile)
            config["JSON_EDITOR_PREVIEW"] = "0"
        if args.check:
            return
        if not args.notes or not args.notes.is_file():
            parser.error("Provide --notes")
        notes = args.notes.read_text(encoding="utf-8").strip().encode()
        if not 0 < len(notes) <= 32768:
            parser.error("Provide 1 to 32768 bytes of release notes")
        # Keep local paths out of Rust panic messages and embedded file names.
        config["RUSTFLAGS"] = "--remap-path-prefix=" + str(Path.home()) + "=/build"
        command = [root / "scripts/bundle-macos.sh"]
        if args.distribution:
            command.append("--distribution")
        subprocess.run(command, env={**os.environ, **config}, check=True)
        for path in (app / "Contents/PlugIns/JSONPreview.appex", app):
            if args.distribution:
                verify_signature(path, team)
            for entry in path.rglob("*"):
                if entry.is_file() and (b"/Users/" in entry.read_bytes() or b"BEGIN PRIVATE KEY" in entry.read_bytes()):
                    raise ValueError(f"Unexpected private path or key in {entry.name}")
    elif args.profile or args.notes or args.key:
        parser.error("Local packages do not use notary or update credentials")
    run("codesign", "--verify", "--strict", "--deep", app)
    run("plutil", "-lint", app / "Contents/PlugIns/JSONPreview.appex/Contents/Info.plist")
    version = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        parser.error("Expected X.Y.Z")
    folder = bundle / ("distribution" if args.distribution else "preview" if args.preview else "dmg")
    folder.mkdir(exist_ok=True)
    name = f"JSON-Editor-{version}-arm64.dmg"
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        stage = Path(temp) / "volume"
        stage.mkdir()
        run("ditto", app, stage / app.name)
        (stage / "Applications").symlink_to("/Applications")
        image = Path(temp) / name
        run("hdiutil", "create", "-volname", "JSON Editor", "-srcfolder", stage,
            "-fs", "HFS+", "-format", "UDZO", image)
        if args.distribution:
            run("codesign", "--timestamp", "--sign", config["JSON_EDITOR_DEVELOPER_ID"], image)
            verify_signature(image, team, runtime=False)
            notarize(image, args.profile)
            verify_signature(image, team, runtime=False)
        run("hdiutil", "verify", image)
        if args.distribution or args.preview:
            run(sys.executable, root / "scripts/sign-update.py", image, "--key", args.key, "--notes", args.notes)
            verify_manifest(image, config["JSON_EDITOR_UPDATE_PUBKEY"])
        image.replace(folder / name)
        if args.distribution or args.preview:
            (image.parent / "latest-macos.json").replace(folder / "latest-macos.json")
    print(folder / name)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError) as err:
        sys.exit(str(err))
