"""Produce the signed manifest for an already signed and notarized release DMG."""
import argparse
import base64
import datetime
import hashlib
import json
from pathlib import Path
import re
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("dmg", type=Path)
parser.add_argument("--key", required=True, type=Path)
parser.add_argument("--notes", required=True, type=Path)
parser.add_argument("--min-macos", default="15.0.0")
args = parser.parse_args()
match = re.fullmatch(r"JSON-Editor-(\d+\.\d+\.\d+)-arm64\.dmg", args.dmg.name)
if not match or not re.fullmatch(r"\d+\.\d+\.\d+", args.min_macos):
    parser.error("Expected JSON-Editor-X.Y.Z-arm64.dmg and an X.Y.Z minimum system version")
size = args.dmg.stat().st_size
notes = args.notes.read_text(encoding="utf-8").strip()
if not 0 < size <= 256 * 1024**2 or len(notes.encode()) > 32768:
    parser.error("DMG size must be 1 byte to 256 MiB and notes at most 32 KiB")
sha = hashlib.sha256()
with args.dmg.open("rb") as file:
    for block in iter(lambda: file.read(65536), b""):
        sha.update(block)
data = json.dumps({
    "product": "com.stelmachsystems.jsoneditor", "version": match[1],
    "target": "darwin-aarch64", "minMacos": args.min_macos,
    "published": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
    "notes": notes, "size": size, "sha256": sha.hexdigest(),
}, ensure_ascii=False).encode()
signature = subprocess.check_output(
    ["/usr/bin/openssl", "dgst", "-sha256", "-sign", args.key], input=data
)
manifest = json.dumps({
    "payload": base64.b64encode(data).decode(),
    "signature": base64.b64encode(signature).decode(),
})
if len(manifest) > 96 * 1024:
    parser.error("Encoded manifest exceeds 96 KiB")
output = args.dmg.with_name("latest-macos.json")
output.write_text(manifest, encoding="utf-8")
print(output)
