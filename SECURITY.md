# Security and privacy

JSON Editor is a development preview. Use a copy of important documents and review changes before saving. Only the current development version is being maintained.

## Reporting a vulnerability

If GitHub offers **Security → Report a vulnerability** on this repository, use the private form. If it is unavailable, open a minimal issue asking the maintainer to arrange a private channel. Keep the issue free of vulnerability details, proof of concept, logs, contact details and user data.

In private, include the affected version, platform, impact and minimal steps using synthetic data. Never send live credentials, signing files or a real customer document.

## Preview updates

The initial DMG is ad hoc signed and has no Apple notarization. Gatekeeper may block it. Keep macOS protections enabled. Starting with the 0.1.1 DMG, the app verifies the preview manifest with an embedded project key and checks the package size and SHA-256 digest again before mounting the image read-only. Source builds without the key cannot install updates in place.

Save your work before installing. The previous application is backed up as `JSON-Editor-previous.zip` in the app data folder under `Rollback`. If the new app fails after macOS accepts the launch request, restore this backup manually. It does not contain your documents.

## Local data

- Session state, drafts, saved versions and recent file paths can outlive a tab. Treat `~/Library/Application Support/com.stelmachsystems.jsoneditor/` and its backups as sensitive. The editor adds no encryption to these copies.
- Since 0.1.2 the editor retains the previous session alongside the current one. A closed draft may remain in `session.previous.json` or an associated large draft file. Damaged snapshots saved as `recovery-*.json` are kept for manual recovery. Draft checksums detect accidental corruption. They do not authenticate local data.
- Choose trusted schema folders. A selected local schema can read relative JSON dependencies within its folder and subfolders, up to 32 files and 8 MiB total. References cannot initiate network downloads.
- Review destinations and headers before importing an HTTP request. Fetching a schema contacts its provider. JWT inspection decodes data without authenticating it.
- Manual checks in local builds read the version and build numbers from the public GitHub source tree. This comparison cannot authorize a package download. Keep key material, provisioning profiles and release credentials outside the checkout.
- Review both the current tree and Git history before sharing a repository. If a secret ever enters version control, revoke or rotate it and address the history before sharing.
