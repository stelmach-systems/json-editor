# Contributing to JSON Editor

Issues and pull requests in English or Polish are welcome. For security concerns, see [SECURITY.md](SECURITY.md).

## Reproduce a problem

Start with [orbit.json](examples/orbit.json) or create a small synthetic document. Include your macOS version, Apple chip, app version or commit, file format, approximate size and the steps that trigger the problem. Say what happened and what you expected. For large files, describe how to generate a sample locally.

Review screenshots, paths and logs before sharing. Omit real payloads, access tokens, account details and private repository URLs. Never attach your session directory.

## Make a change

1. Follow [the build instructions](README.md#start). Use a topic branch and keep the diff focused.
2. Add a regression test for behavior changes. For source edits, check nearby whitespace, duplicate keys and numeric spelling. For UI changes, cover English and Polish, light and dark themes, keyboard focus and icon hints.
3. Run [the checks](README.md#dev) relevant to your change. Use `scripts/bundle-macos.sh` for Finder integration. Keep large fixtures in the ignored `bench-data/` directory.
4. Explain the behavior, include your test results and list checks you could not run. Update affected examples, docs and translations.

The source is licensed under [MIT](LICENSE). Keep third-party notices when updating bundled data. Avoid including local build products, keys, credentials or signing profiles in a patch.
