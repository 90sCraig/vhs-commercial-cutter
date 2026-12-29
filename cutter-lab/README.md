# Cutter Lab (development)

This experimental Rust detector and browser editor runs separately from the Electron app at the repository root. Review suggested breaks before exporting.

Install Rust with edition 2024 support and put `ffmpeg` and `ffprobe` on PATH. From this directory:

```sh
cargo test --locked
cargo run --release --locked -- "/path/to/recording.mkv"
```

Keep the process running while editing. Project state lives under `CutterProjects/` in the working directory. The optional historical benchmark needs a separate local fixture (`--benchmark FIXTURE.json`); it is not needed for builds, tests or editing.

## Browser regression test

Run `cargo build --locked`, then `python tests/editor.py` with Python Playwright and its Chromium installed. Set `CHROMIUM` to use a compatible existing executable. The test launches the real local server with a temporary FFmpeg recording. It injects controlled provisional and final rows for edit cases, checks draft recovery and saved decisions against the server, and decodes a twelve-cut export. This tests editing and timing, not real-world detection quality.

## Electron comparators

From a full clone with `main` and `codex/whole-break-beta` fetched, run `node tests/electron.cjs production VIDEO NEW_RESULT` and repeat with `beta` and a different output path. Keep outputs outside the repo. This runs the original `detect()` with defaults from pinned Git revisions, not the Lab implementation or the Electron GUI. Record the FFmpeg/FFprobe versions and set `FFMPEG_PATH` and `FFPROBE_PATH` to the same binaries used for Lab. The adapter checks the source stamp, FFmpeg exit and final progress; these are not independent proof of gap-free decoding. Compare the results against the expected source clocks before scoring. Neither comparator implements a Lab analysis cache.
