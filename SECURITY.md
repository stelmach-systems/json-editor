# Security and privacy

JSON Editor is a development preview. Use a copy of important documents and review changes before saving. Only the current development version is being maintained.

## Reporting a vulnerability

If GitHub offers **Security → Report a vulnerability** on this repository, use the private form. If it is unavailable, open a minimal issue asking the maintainer to arrange a private channel. Keep the issue free of vulnerability details, proof of concept, logs, contact details and user data.

In private, include the affected version, platform, impact and minimal steps using synthetic data. Never send live credentials, signing files or a real customer document.

## Local data

- Session state, drafts, saved versions and recent file paths can outlive a tab. Treat `~/Library/Application Support/com.stelmachsystems.jsoneditor/` and its backups as sensitive. The editor adds no encryption to these copies.
- Review destinations and headers before importing an HTTP request. Fetching a schema contacts its provider. JWT inspection decodes data without authenticating it.
- Manual checks in local builds read the version and build numbers from the public GitHub source tree. This comparison cannot authorize a package download. Keep key material, provisioning profiles and release credentials outside the checkout.
- Review both the current tree and Git history before sharing a repository. If a secret ever enters version control, revoke or rotate it and address the history before sharing.
