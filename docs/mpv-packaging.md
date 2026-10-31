# Bundled mpv runtime and corresponding sources

VHS Commercial Cutter 0.9.0-beta.2 bundles the unmodified MSYS2 UCRT64 mpv 0.41.0-10 executable and the DLLs it imports. It runs as a separate process over local IPC. New preferences select mpv; existing player preferences are preserved. The built-in player remains available in Settings.

## Provenance and verification

`mpv-runtime-manifest.json` records every shipped executable/DLL, its SHA256, owning package, exact version, official binary URL and checksum, source archive URL and checksum, license identifiers, and build-recipe hash. Windows system DLLs are listed separately and are not redistributed.

Each binary archive was checked against the official MSYS2 UCRT64 package database. Each corresponding source archive's PKGBUILD was hashed and matched against the owning binary package's embedded .BUILDINFO. 132 runtime files come from 106 binary packages and 104 distinct source archives. Their license notices and build records are included alongside mpv in resources/mpv/licenses and resources/mpv/build-info.

Official repositories: https://repo.msys2.org/mingw/ucrt64/ and https://mirror.msys2.org/mingw/sources/

## Source access

The beta release includes `mpv-sources-0.41.0-beta.2-part*.tar`, containing the exact source archives for the shipped runtime. These contain upstream sources, MSYS2 build recipes and patches. Asset checksums and membership are in `mpv-source-assets.json`. Download these source assets from the same GitHub release as the installer:
https://github.com/90sCraig/vhs-commercial-cutter/releases/tag/v0.9.0-beta.2

Extract the outer tar, then extract a component's .src.tar.zst to inspect its PKGBUILD, source files and patches. Build using MSYS2's UCRT64 toolchain and makepkg-mingw; the included .BUILDINFO files record build-tool and dependency versions. Toolchain/setup documentation: https://www.msys2.org/wiki/Creating-Packages/

## Recreate the runtime

Run `npm run prepare:mpv -- --download` to fetch pinned binary archives, verify their checksums and build records, and stage the selected runtime files and notices. Cached archives live under output/msys2/binary. Packaging uses vendor/mpv-msys2; the older development runtime is not shipped.

Source archive URLs and checksums are pinned in the runtime manifest. Save those archives under output/msys2/sources and run `node scripts/build-mpv-sources.js` to verify them and assemble the release source assets. The release command verifies those assets before publication.

This does not promise bit-identical rebuilding on an arbitrary toolchain. The sources and build metadata identify the distributed binaries; Windows/system libraries and toolchains are separate prerequisites.
