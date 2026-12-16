"""Offline release checks. No developer account, persistent keys or uploads."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import release_macos as release


class ReleaseTests(unittest.TestCase):
    def test_manifest_matches_only_the_original_image(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            public = release.init_key(directory).read_text()
            private = directory / release.PRIVATE.name
            self.assertEqual(private.stat().st_mode & 0o777, 0o600)
            self.assertEqual(release.check_key(private, public), public)
            with self.assertRaises(ValueError):
                release.check_key(private, public + "changed")
            with self.assertRaises(ValueError):
                release.init_key(directory)
            notes = directory / "notes"
            notes.write_text("Test wydania 🍏", encoding="utf-8")
            dmg = directory / "JSON-Editor-1.10.0-arm64.dmg"
            dmg.write_bytes(b"test-image")
            subprocess.run([sys.executable, release.ROOT / "scripts/sign-update.py",
                            dmg, "--notes", notes, "--key", private], check=True, capture_output=True)
            release.verify_manifest(dmg, public)
            dmg.write_bytes(b"test-Image")
            with self.assertRaises(ValueError):
                release.verify_manifest(dmg, public)

    def test_channel_authenticates_before_downloading_dmg(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            public = release.init_key(directory).read_text()
            notes = directory / "notes"
            notes.write_text("Test", encoding="utf-8")
            dmg = directory / "JSON-Editor-1.10.0-arm64.dmg"
            dmg.write_bytes(b"test-image")
            subprocess.run([sys.executable, release.ROOT / "scripts/sign-update.py",
                            dmg, "--notes", notes, "--key", directory / release.PRIVATE.name],
                           check=True, capture_output=True)
            run = subprocess.run
            requests = []

            def transport(args, **kwargs):
                if args[0] == release.OPENSSL:
                    return run(args, **kwargs)
                if args[0] == "/usr/bin/curl":
                    requests.append(args[-1])
                    dest = args[args.index("--output") + 1]
                    dest.write_bytes((directory / dest.name).read_bytes())
                else:
                    self.assertEqual(args[:3], ["/usr/bin/xcrun", "stapler", "validate"])
                    requests.append("validate")
                return subprocess.CompletedProcess(args, 0)

            with patch.object(release, "check_repo", return_value="org/updates"), \
                    patch.object(release, "configured_public", return_value=public), \
                    patch.object(release.subprocess, "run", side_effect=transport):
                release.check_published("1.10.0")
                self.assertEqual(requests, [
                    "https://github.com/org/updates/releases/latest/download/latest-macos.json",
                    "https://github.com/org/updates/releases/download/v1.10.0/" + dmg.name,
                    "validate",
                ])
                requests.clear()
                with self.assertRaises(ValueError):
                    release.check_published("1.11.0")
                self.assertEqual(len(requests), 1)
                requests.clear()
                (directory / "latest-macos.json").write_text('{"payload":"bad","signature":"AAAA"}')
                with self.assertRaises(ValueError):
                    release.check_published("1.10.0")
                self.assertEqual(len(requests), 1)

    def test_unique_application_identity(self):
        name = "Developer ID Application: Example (ABCD123456)"
        row = f'  1) {"A"*40} "{name}"\n'
        installer = row.replace("Application", "Installer")
        self.assertEqual(release.select_identity(row + installer, None)[2], "ABCD123456")
        self.assertEqual(release.select_identity(row, "A"*40)[1], name)
        for listing in (installer, "", row + row):
            with self.assertRaises(ValueError):
                release.select_identity(listing, None)

    @patch("release_macos.subprocess.run")
    def test_public_channel(self, run):
        repo = "org/json-editor-releases"
        for name in ("org/..", "org/name?url", "https://example.com", "../repo"):
            with self.assertRaises(ValueError):
                release.check_repo(name)
        run.assert_not_called()
        for private in (True, False):
            run.return_value = subprocess.CompletedProcess([], 0, stdout=json.dumps(
                {"full_name":repo, "private":private}))
            if private:
                with self.assertRaises(ValueError):
                    release.check_repo(repo)
            else:
                self.assertEqual(release.check_repo(repo), repo)

    @patch("release_macos.subprocess.run")
    def test_rejection_stops_before_stapling(self, run):
        run.return_value = subprocess.CompletedProcess([], 0, stdout='{"id":"test","status":"Invalid"}')
        with self.assertRaises(ValueError):
            release.notarize("test.dmg", "test")
        self.assertEqual(run.call_count, 1)

    @patch("release_macos.subprocess.run")
    def test_accepted_ticket_is_stapled_then_validated(self, run):
        run.return_value = subprocess.CompletedProcess([], 0, stdout='{"id":"test","status":"Accepted"}')
        release.notarize("test.dmg", "test")
        self.assertEqual([call.args[0][2] for call in run.call_args_list],
                         ["submit", "staple", "validate"])

    @patch("release_macos.subprocess.run")
    def test_signing_identity_and_runtime(self, run):
        good = ("TeamIdentifier=ABCD123456\nAuthority=Developer ID Application: Example (ABCD123456)\n"
                "Timestamp=2026-01-01\nCodeDirectory flags=0x10000(runtime)\n")
        path = Path("test.app")
        run.return_value = subprocess.CompletedProcess([], 0, stderr=good)
        release.verify_signature(path, "ABCD123456")
        for missing in ("runtime", "Developer ID Application", "Timestamp", "ABCD123456"):
            run.return_value = subprocess.CompletedProcess([], 0, stderr=good.replace(missing, ""))
            with self.assertRaises(ValueError):
                release.verify_signature(path, "ABCD123456")


if __name__ == "__main__":
    unittest.main()
