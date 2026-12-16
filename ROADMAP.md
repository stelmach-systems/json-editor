# Roadmap

JSON Editor is a source preview for Apple Silicon Macs running macOS 15 or later. These priorities describe work to investigate. There is no release schedule.

## Check the experience on the minimum supported system

- Repeat the Finder, Dock and Quick Look tests on macOS 15 with an M4. Check cold launch, idle memory, first visible content and time until a large tree accepts input.
- Measure both formatted and single-line files. Record file size, longest line, node count, build mode, chip and OS. Keep [parser timings](scripts/bench-macos.sh) separate from the time a user waits.
- Exercise recovery after interruption, conflicting disk writes and failed saves with disposable documents. Check that unsaved tabs, bookmarks and the selected node return.

## Make the limits easier to understand

- Test keyboard-only navigation, VoiceOver, focus after a repair and contrast in both themes.
- Expand regression cases for duplicate keys, array moves, large integers, deep structures, line endings and the boundary between text and tree editing.
- Review how the comparison limit, partial JSONPath support, schema references and potentially lossy conversions are explained in the interface.

## Distribution

The focus is the GitHub source project. Local builds include an optional Finder extension. No binary release or active installer feed is promised. Any future downloadable build needs separate signing, verification and an end-to-end update test.

See the [current feature matrix and test notes in Polish](SPEC.md) and [contribution guide](CONTRIBUTING.md).
