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
