"""Check the README translations, local links, inline artwork and sample data."""
import json
import re
from pathlib import Path
from xml.etree import ElementTree

root = Path(__file__).resolve().parents[1]
pages = {root / "README.md", *(root / "docs/i18n").glob("README.*.md")}
docs = pages | set(root.glob("*.md")) | set((root / "docs").glob("*.md"))
docs.add(root / "app/src-tauri/schemas/README.md")
version = json.loads((root / "app/src-tauri/tauri.conf.json").read_text())["version"]


def check(ok, reason):
    if not ok:
        raise SystemExit(reason)


def anchors(path):
    text = path.read_text(encoding="utf-8")
    headings = re.findall(r"^#+ (.+)$", text, re.M)
    return set(re.findall(r'<a id="([^"]+)">', text)) | {
        re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings
    }


count = 0
for page in sorted(docs):
    text = page.read_text(encoding="utf-8")
    linked = {page}
    for ref in re.findall(r"\]\(([^)]+)\)", text):
        if ref.startswith("https://"):
            continue
        name, _, fragment = ref.partition("#")
        target = (page.parent / name).resolve() if name else page
        check(root in target.parents and target.exists(), f"{page.name} → {ref}")
        if fragment:
            check(fragment in anchors(target), f"{page.name} → {ref}")
        linked.add(target)
        count += 1
    if page in pages:
        check(pages <= linked, f"Missing language in {page.name}")
        check(version in text and "npm run tauri dev" in text, page.name)
        for asset in ["banner", "editor", "paths", "compare"]:
            check(root / f"docs/assets/{asset}.svg" in linked, page.name)
        for example in ["orbit", "orbit-next"]:
            check(root / f"examples/{example}.json" in linked, page.name)

for path in (root / "docs/assets").glob("*.svg"):
    svg = ElementTree.parse(path).getroot()
    check(svg.findtext("{http://www.w3.org/2000/svg}title"), path.name)
    for node in svg.iter():
        check(node.tag.split("}")[-1] not in ("script", "foreignObject"), path.name)
        for key, value in node.attrib.items():
            if key.endswith("href"):
                check(value.startswith("#"), path.name)

original = (root / "examples/orbit.json").read_text()
check('"rate": 2.370' in original, "Missing trailing zero")
sample = json.loads(original)
check(sample["id"] == 9007199254740993, "Unexpected sample ID")
check(sample["probes"][1] == {"name": "Europa", "online": False}, "Wrong probe")
check(original.replace('"online": false', '"online": true') ==
      (root / "examples/orbit-next.json").read_text(), "Expected one change")
print(f"{len(pages)} README languages, {count} local links, SVG and examples OK")
