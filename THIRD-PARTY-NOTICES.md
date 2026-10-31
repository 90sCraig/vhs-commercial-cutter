# Third-Party Notices

VHS Commercial Cutter bundles and uses the following third-party software.

## FFmpeg
This application bundles **FFmpeg** (`ffmpeg` and `ffprobe`) and invokes it as a
separate process for all video/audio analysis and encoding.

- The bundled `ffmpeg` is the **gyan.dev "essentials" Windows build of FFmpeg
  6.1.1**, configured with `--enable-gpl --enable-version3`, and is therefore
  under the **GNU GPL v3 or later**. It is redistributed unmodified.
- It ships via the `ffmpeg-static` npm package (5.3.0), which declares
  `GPL-3.0-or-later`. `ffprobe` comes from `ffprobe-static`.
- FFmpeg project and sources: https://ffmpeg.org  ·  https://git.ffmpeg.org/ffmpeg.git
- Windows build and its sources: https://www.gyan.dev/ffmpeg/builds/
- GPL v3 text: https://www.gnu.org/licenses/gpl-3.0.html
- FFmpeg is a trademark of Fabrice Bellard, originator of the FFmpeg project.

The app itself (MIT, see LICENSE) does not link against FFmpeg. It runs the
binaries as separate processes and passes them arguments.

## Electron
Built on **Electron** (MIT) and Chromium/Node.js. See https://electronjs.org.

## Brand fonts
The interface bundles unmodified Latin webfont subsets distributed by Google Fonts:

- Archivo and Archivo Narrow (Omnibus-Type): SIL Open Font License 1.1.
- IBM Plex Mono (IBM): SIL Open Font License 1.1.
- Permanent Marker (Font Diner): Apache License 2.0.

Font binaries and the complete license texts are in `renderer/brand/fonts/`.
They load locally; the application does not contact Google Fonts at runtime.
Source: https://fonts.google.com/ and https://github.com/google/fonts.

## mpv

This beta bundles the unmodified MSYS2 UCRT64 mpv 0.41.0-10 executable and its imported DLLs as a separate process. mpv is GPL-2.0-or-later; each component retains its own license. Package license identifiers, pinned source and binary URLs, SHA256 checksums and build-recipe hashes are in docs/mpv-runtime-manifest.json. Runtime license notices and build records are copied under resources/mpv/licenses and resources/mpv/build-info.

The corresponding-source archives, including build recipes and patches, are published as mpv-sources-0.41.0-beta.2-part*.tar on the same GitHub release as the installer. See docs/mpv-packaging.md for extraction/build instructions and docs/mpv-source-assets.json for checksums.
