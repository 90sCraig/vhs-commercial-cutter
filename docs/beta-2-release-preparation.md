# 0.9.0-beta.2 release validation

The release contains the new editing workspace, grouped enhancement controls, native playback and live picture effects.

## Validation

- 84 automated tests pass.
- Embedded packaged playback and live color adjustment pass with the bundled MSYS2 mpv 0.41.0-10 runtime.
- The runtime manifest checksums 132 executable/DLL files from 106 binary packages.
- All 106 package PKGBUILD hashes match their embedded binary .BUILDINFO records.
- 104 corresponding-source archives are included in the separate source release asset; their checksums and asset membership are recorded in mpv-source-assets.json.
- Runtime licenses and build records are included alongside the player.
- Clean-machine installation, hardware variety, monitor/DPI handling and extended audio-sync listening remain beta test coverage limitations.

See mpv-packaging.md for source access and build instructions. Version 0.8.2 remains the stable release; 0.9.0-beta.2 must be published as a prerelease with latest=false.
