# Native playback integration

0.9.0-beta.2 now bundles the verified MSYS2 UCRT64 mpv runtime and its license/build records. Matching source assets accompany the release; see [mpv-packaging.md](mpv-packaging.md). New preferences use mpv, while existing preferences are preserved. The prototype measurements below describe the earlier development runtime.

Run `npm run start:mpv` to use mpv in the normal editor, or choose **Settings →
Video player → mpv** and restart. The built-in player remains available. If the
runtime is absent the app uses the built-in player and explains why.

Runtime lookup: `resources/mpv/mpv.exe`, `vendor/mpv/mpv.exe`, then the verified
development runtime at `output/mpv-runtime/mpv.exe`. Runtime provenance and initial
seek benchmarks are recorded in [mpv-prototype.md](mpv-prototype.md).

## What is connected

- Original tape playback, saved source position and the timeline playhead.
- Timeline/clip selection, clip ranges, Check start/end with native range limits.
- Frame stepping, scrubbing, play/pause and the editor's keyboard profiles.
- Fixed audio offset, passed to mpv as audio delay.
- The existing FFmpeg effects sample, source-time mapping and return to tape.
- Reload player, process shutdown and stale-source event isolation.

The editor calls `getPlayer()` for transport; the browser element and native
adapter expose the same media-style properties/events. The main-process service
serializes playback operations, validates requests and hides raw mpv commands.
The source is always the original in native mode, even when a detection proxy
exists. Detector and exporter continue to use their existing pipelines.

## Limits of this beta

On Windows video now appears in a dedicated Win32 child surface inside the
editor. Build the small surface host with `npm run build:video-host` before a
development launch. `pack` and `dist` build and copy it outside the ASAR.
The helper uses a narrow bounds/visibility protocol and exits when its parent
or input pipe closes. The renderer tracks layout, DPI/zoom and hides the surface
for settings, help and processing dialogs. mpv uses an explicit D3D11 window
context. This passed visible playback on the long test tape; directly parenting
mpv to Chromium in the first prototype did not.

If creating the host fails, playback falls back to the separate window and the
editor explains that mode. Launch with `electron . --mpv --mpv-window` to force
that fallback for diagnosis. CSS picture adjustments cannot affect native video:
the interface explicitly directs users to render an
effects sample. Samples use the same processing pipeline as export.

The packaged player lives in resources/mpv, staged from vendor/mpv-msys2. Installer and portable playback are checked locally. Multi-monitor, hardware variety and clean-machine coverage remain beta testing priorities.

## Acceptance before release

Local embedded check (2026-10-25): the original 6h30m network MKV displayed
inside the main editor, restored the saved 3:07:27 position and 87 segments
(43 saved), and played Check start visibly from 3:07:15. Settings hid the
native surface correctly. Renderer reload removed the old player and reopened
successfully. All 81 regression tests passed. These checks do not establish
audio sync or multi-monitor/DPI coverage.

Verify multiple source formats, irregular timestamps, frame/export alignment,
audio sync by listening, restoration sample correspondence, keyboard focus in
the editor and native surface, monitor/DPI moves, resize/minimize, recovery after
access loss or a failed video surface, and clean
shutdown. Use source-relative timestamps throughout; never save sample-relative
positions as tape cut points.
