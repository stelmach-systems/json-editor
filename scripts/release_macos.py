"""Local checks and signatures for JSON Editor releases. Never print signing keys."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
KEY_DIR = Path.home() / "Library/Application Support/JSON Editor Release"
PRIVATE = KEY_DIR / "update-private.pem"
PUBLIC = KEY_DIR / "update-public.pem"
DEFAULT_PROFILE = "json-editor-notary"
OPENSSL = "/usr/bin/openssl"
DEFAULT_REPO = "stelmach-systems/json-editor-releases"


def public_part(key):
    return subprocess.check_output(
        [OPENSSL, "rsa", "-in", key, "-pubout"], stderr=subprocess.DEVNULL, text=True
    )


def init_key(directory=KEY_DIR):
    """Create one pair outside the checkout. Refuse to replace an existing key."""
    if directory.resolve().is_relative_to(ROOT) or directory.is_symlink():
        raise ValueError("Katalog kluczy musi znajdować się poza repozytorium.")
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    if directory.stat().st_mode & 0o077:
        raise ValueError("Katalog kluczy wymaga prywatnych uprawnień 0700.")
    private, public = directory / PRIVATE.name, directory / PUBLIC.name
    if os.path.lexists(private) or os.path.lexists(public):
        raise ValueError("Klucz już istnieje. Nie zmieniono żadnego pliku.")
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        tmp_key = Path(tmp) / private.name
        subprocess.run([OPENSSL, "genrsa", "-out", tmp_key, "3072"],
                       check=True, stderr=subprocess.DEVNULL)
        tmp_key.chmod(0o600)
        pem = public_part(tmp_key)
        tmp_pub = Path(tmp) / public.name
        tmp_pub.write_text(pem, encoding="ascii")
        os.link(tmp_key, private)
        os.link(tmp_pub, public)
    return public


def check_key(key, expected):
    if not key.is_file():
        raise ValueError("Brak klucza aktualizacji. Użyj --init-key lub wskaż istniejący przez --key.")
    if key.resolve().is_relative_to(ROOT) or key.stat().st_mode & 0o077:
        raise ValueError("Klucz prywatny musi być poza repozytorium i dostępny tylko dla właściciela.")
    actual = public_part(key)
    if not expected or actual.strip() != expected.strip():
        raise ValueError("Brak zgodnego klucza publicznego. Sprawdź JSON_EDITOR_UPDATE_PUBKEY.")
    return actual


def select_identity(listing, requested):
    matches = re.findall(r'([A-Fa-f0-9]{40})\s+"(Developer ID Application: [^"]+ \(([A-Z0-9]{10})\))"', listing)
    if requested:
        matches = [m for m in matches if requested in m[:2]]
    if not matches:
        raise ValueError("Brak ważnej tożsamości Developer ID Application z kluczem prywatnym.")
    if len(matches) > 1:
        raise ValueError("Wybierz tożsamość w JSON_EDITOR_DEVELOPER_ID (pełna nazwa lub SHA-1).")
    return matches[0]


def check_repo(repo):
    if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9-]*/[a-zA-Z0-9_.-]+", repo) or repo.split("/")[1] in (".",".."):
        raise ValueError("Oczekiwano repozytorium GitHub w formacie właściciel/nazwa.")
    # An authenticated gh lookup alone would silently accept a private channel.
    result = subprocess.run(["/usr/bin/curl", "-q", "--silent", "--fail", "--max-time", "15",
                             "--proto", "=https", "https://api.github.com/repos/" + repo],
                            capture_output=True)
    if result.returncode:
        raise ValueError(f"Brak anonimowego dostępu do {repo}. Sprawdź sieć i widoczność repozytorium.")
    data = json.loads(result.stdout)
    if data.get("private") is not False or data.get("archived") or data.get("full_name","").lower() != repo.lower():
        raise ValueError("Repozytorium wydań musi być publiczne, aktywne i zgodne z konfiguracją.")
    return repo


def check_profile(profile):
    result = subprocess.run(["/usr/bin/xcrun", "notarytool", "history", "--keychain-profile", profile,
                             "--output-format", "json"], capture_output=True, timeout=40)
    if result.returncode:
        raise ValueError(f"Nie udało się potwierdzić profilu {profile}. Sprawdź pęk kluczy i połączenie z Apple.")
    return profile


def configured_public():
    expected = os.getenv("JSON_EDITOR_UPDATE_PUBKEY")
    if expected is None and PUBLIC.is_file():
        expected = PUBLIC.read_text(encoding="ascii")
    return expected


def preflight(key, profile):
    def identity():
        listing = subprocess.check_output(
            ["/usr/bin/security", "find-identity", "-v", "-p", "codesigning"], text=True
        )
        return select_identity(listing, os.getenv("JSON_EDITOR_DEVELOPER_ID"))

    def keys():
        return check_key(key, configured_public())

    results = {}
    checks = [
        ("Developer ID", identity),
        ("Klucze aktualizacji", keys),
        ("Profil Apple", lambda: check_profile(profile)),
        ("Kanał GitHub", lambda: check_repo(os.getenv("JSON_EDITOR_RELEASE_REPO", DEFAULT_REPO))),
    ]
    for label, fn in checks:
        try:
            results[label] = fn()
            print(f"OK  {label}")
        except (OSError, ValueError, subprocess.SubprocessError) as err:
            print(f"!!  {label} — {err}")
    if len(results) != len(checks):
        raise ValueError("Konfiguracja jest niepełna. Nie wysłano aplikacji.")
    fingerprint, _, team = results["Developer ID"]
    return {
        "JSON_EDITOR_DEVELOPER_ID": fingerprint,
        "JSON_EDITOR_UPDATE_PUBKEY": results["Klucze aktualizacji"],
        "JSON_EDITOR_RELEASE_REPO": results["Kanał GitHub"],
    }, team


def verify_signature(path, team, runtime=True):
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--deep", path], check=True)
    info = subprocess.run(["/usr/bin/codesign", "-dv", "--verbose=4", path],
                          capture_output=True, text=True, check=True).stderr
    if (f"TeamIdentifier={team}" not in info.splitlines()
            or "Authority=Developer ID Application: " not in info
            or "Timestamp=" not in info
            or (runtime and not re.search(r"flags=.*\bruntime\b", info))):
        raise ValueError(f"Nieprawidłowy podpis dystrybucyjny pakietu {path.name}.")


def notarize(image, profile):
    result = subprocess.run(["/usr/bin/xcrun", "notarytool", "submit", image,
                             "--keychain-profile", profile, "--wait", "--output-format", "json"],
                            capture_output=True, text=True)
    try:
        report = json.loads(result.stdout)
    except ValueError:
        raise ValueError("Brak odpowiedzi JSON z notarytool. Sprawdź notarytool history.") from None
    submission = report.get("id")
    print(f"Identyfikator zgłoszenia Apple — {submission}")
    if result.returncode or not submission or report.get("status") != "Accepted":
        raise ValueError(f"Apple nie potwierdziło notaryzacji. Sprawdź notarytool log {submission}.")
    for action in ("staple", "validate"):
        subprocess.run(["/usr/bin/xcrun", "stapler", action, image], check=True)


def verified_metadata(manifest, public):
    if manifest.stat().st_size > 96 * 1024:
        raise ValueError("Manifest przekracza 96 KiB.")
    envelope = json.loads(manifest.read_bytes())
    payload = base64.b64decode(envelope["payload"], validate=True)
    with tempfile.TemporaryDirectory() as tmp:
        key = Path(tmp) / "public.pem"
        signature = Path(tmp) / "signature"
        key.write_text(public, encoding="ascii")
        signature.write_bytes(base64.b64decode(envelope["signature"], validate=True))
        subprocess.run([OPENSSL, "dgst", "-sha256", "-verify", key, "-signature", signature],
                       input=payload, check=True)
    meta = json.loads(payload)
    if (meta["product"] != "com.stelmachsystems.jsoneditor" or meta["target"] != "darwin-aarch64"
            or not re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", meta["version"])
            or not 0 < meta["size"] <= 256 * 1024**2):
        raise ValueError("Nieobsługiwane wydanie.")
    return meta


def verify_manifest(image, public):
    """Check the final bytes, including the notarization ticket, before export."""
    meta = verified_metadata(image.with_name("latest-macos.json"), public)
    digest = hashlib.sha256()
    with image.open("rb") as file:
        for chunk in iter(lambda: file.read(65536), b""):
            digest.update(chunk)
    if (image.name != f"JSON-Editor-{meta['version']}-arm64.dmg"
            or meta["size"] != image.stat().st_size or meta["sha256"] != digest.hexdigest()):
        raise ValueError("Manifest nie odpowiada ostatecznemu obrazowi DMG.")


def check_published(expected_version):
    """Exercise the anonymous download path without opening or mounting the image."""
    public = configured_public()
    if not public:
        raise ValueError("Brak publicznego klucza aktualizacji.")
    repo = check_repo(os.getenv("JSON_EDITOR_RELEASE_REPO", DEFAULT_REPO))

    def download(asset, dest, limit):
        subprocess.run(["/usr/bin/curl", "-q", "--fail", "--silent", "--show-error",
                        "--location", "--max-redirs", "5", "--proto", "=https",
                        "--proto-redir", "=https", "--max-filesize", str(limit),
                        "--max-time", "300", "--output", dest,
                        f"https://github.com/{repo}/releases/{asset}"], check=True)

    with tempfile.TemporaryDirectory() as tmp:
        manifest = Path(tmp) / "latest-macos.json"
        download("latest/download/latest-macos.json", manifest, 96 * 1024)
        meta = verified_metadata(manifest, public)
        if meta["version"] != expected_version:
            raise ValueError(f"Oczekiwano wersji {expected_version}. Kanał zwraca {meta['version']}.")
        image = Path(tmp) / f"JSON-Editor-{expected_version}-arm64.dmg"
        download(f"download/v{expected_version}/{image.name}", image, meta["size"])
        verify_manifest(image, public)
        subprocess.run(["/usr/bin/xcrun", "stapler", "validate", image], check=True)
        print(f"Potwierdzono wersję {expected_version} z {repo}.")
