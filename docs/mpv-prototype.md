# mpv playback prototype

This is a separate development experiment, not a replacement production player.
It opens a small Electron controller and a separate native mpv video window.
The initial Windows HWND embedding experiment decoded frames but did not show
video reliably; it has been removed from this runnable prototype. The reusable
`src/playback/mpv.js` adapter communicates over a randomly named local pipe.

Run `npm run prototype:mpv -- "Z:\path\to\tape.mkv"` from the project directory.
The development runtime must exist at `output/mpv-runtime/mpv.exe`. Production
packages explicitly exclude `output/`; no mpv binary is included in a release.

The controller reads existing sessions from the normal app's sessions directory.
It never saves edits, changes approval states, writes the source, or exports.
Play/pause, exact jumps, forward/backward frame stepping, and Check start/end
operate on the original recording. Edge review uses per-file start/end limits
and keeps the last frame visible at the end of the range.

## Runtime provenance

- Build linked from https://mpv.io/installation/
- https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261021
- Archive: mpv-x86_64-20261021-git-e471496c56.7z
- SHA256: 4a355f3e89c83fabc730d33fb4e759dfec747806ed2287b61a90d1681b83e8d3
- Reported version: mpv v0.41.0-1227-ge471496c5, FFmpeg N-127893-g9a861e968
- Downloaded unmodified for local testing only. Before redistribution, select
  and document a supported build and satisfy its exact license/source obligations.

## Measured on the problem recording

`node scripts/test-mpv-playback.js "path to source"` writes a machine-readable
report to `output/mpv-playback-results.json`. This live test opens a real window,
checks exact seek settlement AND advancing playback at eight distant/repeated
positions, then verifies forward/backward frame stepping. It does not run during
the unit suite.

On the 6h30m 1920x1080 59.94fps H.264/AAC network MKV, all eight tested seeks
settled within 0.1 seconds of the requested timestamp and took 101–214ms measured
with 100ms polling. Playback advanced after each seek. Frame stepping moved
forward and back by about 16ms. Hardware decoding reported d3d11va.

These are promising prototype results, not proof of every capture format or
frame-accurate export correspondence. Audio sync still needs human listening.

## Remaining acceptance checks

- Verify source frame/timestamp alignment against FFmpeg exports.
- Listen for audio sync at the beginning, middle and end of the tape.
- Repeated start/end review, rapid navigation, cancellation and end-of-file.
- Resize, minimize, focus/keyboard behavior, multiple monitors and DPI.
- Recovery after source access loss or mpv exit.
- Representative interlaced/noisy/variable-timing captures and other formats.
- A production playback interface, timeline/restore integration, distribution
  notices, installer/portable packaging and clean-machine verification.

References: https://mpv.io/manual/stable/#json-ipc and
https://mpv.io/manual/stable/#options-wid
