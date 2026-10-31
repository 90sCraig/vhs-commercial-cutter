<div align="center">

<img src="docs/icon.png" width="128" alt="VHS Commercial Cutter" />

# VHS Commercial Cutter

**Find the commercials in your digitized VHS tapes and save them as clips. Or flip it and keep the show instead, with the ads stripped out.**

![Windows](https://img.shields.io/badge/Windows-x64-2b3136?logo=windows&logoColor=5fce8c)
![Built with Electron](https://img.shields.io/badge/Electron-33-2b3136?logo=electron&logoColor=5fce8c)
![FFmpeg](https://img.shields.io/badge/FFmpeg-bundled-2b3136?logo=ffmpeg&logoColor=5fce8c)
![License](https://img.shields.io/badge/license-MIT-2b3136)

[**Download the latest Windows release**](https://github.com/90sCraig/vhs-commercial-cutter/releases/latest)

Windows x64, tested on Windows 11. Installer and portable both available. FFmpeg is included.

<img src="docs/screenshots/hero.png" alt="VHS Commercial Cutter detecting commercials on a tape" width="880" />

</div>

---

## New in 0.9.0 beta 2

The beta includes embedded mpv playback, live picture enhancement preview, a bottom tape-section list, and separate live/sample-only restoration controls. Existing player preferences are preserved; choose mpv under Settings → Video player if upgrading from the built-in player. Matching mpv runtime sources are provided as separate release assets. [Beta packaging and sources](docs/mpv-packaging.md).

## New in 0.8.1

Sixteen themes, light and dark. The WCRG-TV look is still the default and nothing changes unless you go looking, but if it was never your taste there is now Nord, Dracula, Solarized, Gruvbox, Catppuccin and the rest waiting in Settings, plus **Match system** to follow Windows. See the [changelog](CHANGELOG.md#081) for the full update.

## What it does

Digitize a stack of old tapes and you get hours of footage that is half show, half commercials. The ads are the part nobody archived, and the part worth digging out.

This looks for the fade-to-black and dead air that sit between the program and the ads, then cuts the tape into clips at those points. Keep the commercials as separate clips or one merged reel, or reverse it and keep the show with the ads gone.

Open a tape, detect breaks or cut by hand, review the save/skip choices, and export. Your edits save locally so you can come back later.

## Download & install

Grab the latest [release](https://github.com/90sCraig/vhs-commercial-cutter/releases/latest):

- **`…-Setup-<ver>.exe`** is the installer. Adds a Start-menu shortcut and an uninstaller.
- **`…-Portable-<ver>.exe`** is one exe, no install.

> It is not code-signed, so the first run trips Windows SmartScreen with an "unknown publisher" warning. Click **More info → Run anyway**.

## Sample output

One tape, every ad break pulled out and exported as a single file:

<div align="center">

[<img src="https://i.ytimg.com/vi/vLCmeiwF9JU/sddefault.jpg" alt="Late ’80s Cincinnati Commercials | WKRC Channel 12" width="600" />](https://youtu.be/vLCmeiwF9JU)

<sub>▶ [Late ’80s Cincinnati Commercials | WKRC Channel 12](https://youtu.be/vLCmeiwF9JU) on YouTube</sub>

</div>

## Repairing torn frames

Some capture devices lose sync a few times a second and write a frame split across two positions, with a band of corrupted data between. At full speed it reads as a stutter, so the instinct is to go hunting for a frame rate problem. It is not one. The timestamps are perfectly even, and nothing aimed at frame rate touches it.

<div align="center">

<img src="docs/tear-repair.gif" alt="Before and after: a torn frame rebuilt from its neighbors" width="604" />

<sub>Slowed to a quarter speed. One frame in twenty is torn.</sub>

</div>

The repair rebuilds the broken frame from the two either side, which are undamaged. On the capture above that took 14 torn frames per 500 down to none. Every tape is checked when you open it, and the switch turns itself on if there is anything to fix.

This is a fault in the capture hardware, not the tape, so if one capture has it, everything from that setup probably does. Fix it at the source if you still can. The repair discards real frames, and a clean capture beats a patched one.

## Features

- **Suggests complete commercial breaks for review.** Black intervals identify spot-sized candidates; nearby candidates are grouped into a proposed break with their transitions intact. Check both edges before approving it. Silent audio adds confidence and clip length supplies the initial commercial guess.
- **A timeline you can work in.** Zoom, drag the cut points, split and merge clips, set in and out, step frame by frame from the keyboard. There is a minimap for the wide view.
- **Scrubs fast on huge files.** It builds a small preview copy in the background so a giant MKV or a capture on your network still plays smooth. The cache is yours to control.
- **Clean-up tools.** Denoise and sharpen by tape speed, push brightness, contrast, saturation and gamma, fix the RGB balance, repair torn frames, and pull the audio back in sync when it drifts.
- **Exports how you want.** Commercials or show, merged or separate clips. Keep the source shape or reframe to 4:3, pick a quality, name the files yourself. Resolution and frame rate always follow your source. Cut points also export as CSV and an AviSynth `Trim()` chain for cutting elsewhere.
- **Uses your GPU where it helps.** NVIDIA, Intel or AMD encoding on export, picked on first run, falling back to the CPU by itself if a hardware path fails mid-job. Settings also offers CPU or NVIDIA encoding for preview building, independently of exports. Preview decoding, resizing and commercial detection use the CPU.
- **Safe to walk away from.** A long export keeps the machine awake, stages files beside your output instead of filling the Windows drive, and checks for room before starting rather than dying an hour in. Anything long-running can be stopped mid-run.
- **Sixteen themes, light and dark.** The default is the app's own WCRG-TV look. If it isn't for you, there's Nord, Dracula, Tokyo Night, One Dark, Catppuccin, Gruvbox, Monokai, Rose Pine, Everforest, Solarized and GitHub Light, or **Match system** to follow Windows. Every palette is contrast-checked so small text and readouts stay readable.
- **Nothing else to install.** FFmpeg ships inside the app.
- **Updates when you say so.** It tells you a new version is out, then waits.

## How it compares

VideoReDo and Comskip are what people usually reach for. Both were built for the opposite job: taking commercials **out** of digital TV recordings. This keeps them, and expects an analog capture rather than a broadcast stream.

| | VHS Commercial Cutter | VideoReDo | Comskip |
|---|---|---|---|
| **Built for** | VHS and other analog captures | Digital TV recordings | Digital TV recordings |
| **What you get by default** | The commercials | The show | A list of where the ads are |
| **Finds breaks using** | Black frames; audio silence adds confidence | Manual editing, with ad detection to assist | Black frames, station logo, aspect ratio, scene rate, closed captions |
| **Interface** | Windows app | Windows app | Command line and a config file |
| **How it cuts** | Re-encodes | Smart render: copies what it can, re-encodes only at the cuts | Does not cut. Hands the list to another tool |
| **Cleans up the picture** | Denoise, sharpen, color, torn frames, audio drift | Not its purpose | Not its purpose |
| **Also exports** | Cut points as CSV and an AviSynth `Trim()` chain | The edited file | EDL and many other cutlist formats |
| **Price** | Free, MIT | Paid | Free, GPL v2 |

Where the others win: VideoReDo's smart rendering copies the untouched parts of a file and re-encodes only at the cuts, so it is faster and lossless in between. This re-encodes everything, because VHS captures rarely have a keyframe where you want to cut. Its development stopped after the death of its founder, so it still works but will not gain new versions.

Comskip detects better wherever a station logo or closed captions exist, and it runs unattended. Old analog captures usually have neither: most pre-90s broadcasts carry no logo bug, and consumer capture hardware drops the line 21 captions even though the tape holds them. That gap is what this fills.

Any of the three gets you the show without the ads. This one exists because the other two throw the commercials away.

## Local processing

Your video stays on your computer. Detection, preview building and export all run locally through the bundled FFmpeg. The only outbound connection is an update check against GitHub releases, and nothing downloads or installs without you saying yes.

## Quick start

1. **Open a tape.** Click *Open file…* or drag a video onto the player. MP4, MKV, AVI, MOV and most other things.
2. **Find candidate breaks.** Hit *Detect commercials*, or start cutting by hand. Detection uses black transitions and clip length to suggest commercials; green clips are marked save, gray clips skip.
3. **Check its work.** Click a proposed break, check its start and end with surrounding context, then approve it. Flip save/skip with a click or `K` while the editing area has focus. Drag the white edges, or `S` to split, `M` to merge, `I`/`O` to set in and out.
4. **Pick what you're making.** Commercials or the show, as one merged file or separate clips.
5. **Export.** Choose a folder and go. Export re-encodes from the original at your chosen quality. Detection can scan the smaller preview copy for speed; review the boundaries against your footage. Existing output files are never overwritten.

<div align="center">

<img src="docs/screenshots/guide.png" alt="In-app guide" width="820" />

<sub>The **Guide** walks through all of this.</sub>

<img src="docs/screenshots/settings.png" alt="Settings: theme, proxy cache, encoder, updates" width="820" />

<sub>**Settings** handles the theme, the preview cache, the CPU/GPU encoder, and updates.</sub>

</div>

## Resuming an edit

Cuts and restoration/export settings save automatically on this computer. Reopen
the same, unchanged video file to resume. **Save edits** saves explicitly or retries
a failed save. If saving fails, the app blocks switching tapes and asks before
closing without the unsaved changes. Sessions do not contain the source video;
keep the original file in place. Moving or replacing it starts a new session.

A newly opened tape starts as one skipped clip, so manual cutting works before
detection. Running detection again asks before replacing edits and remains undoable.
Undo history is available until another editing session is loaded.

Editing shortcuts apply in the video/clip editing areas. Use `[` and `]` to move
between clips; Tab keeps its normal focus-navigation behavior.

## Troubleshooting

**It missed commercials.** Raise **Black sensitivity** in Detect and run it again, which makes it treat darker, not-quite-black frames as boundaries. **Silence threshold** changes confidence only; it does not change the cuts. Some tapes have no clean transitions at all, in which case add cuts by hand with `S`.

**It found too many cuts.** Lower **Black sensitivity**. Dark scenes can look like commercial breaks. **Min commercial length** changes the initial save/skip guess: shorter clips stay in the list, marked skip for review. It never removes their footage.

**Segments are whole ad breaks, not single ads.** That is the detector working as designed. It splits at black intervals, and how finely that lands depends on the tape. Use `S` to split a pod into individual spots.

**The picture stutters, and it is not the playback.** If it stutters the same way in the exported file, the capture is probably tearing. See [Repairing torn frames](#repairing-torn-frames).

**Playback is choppy.** Wait for the preview copy to finish building. The badge at the top-left of the player shows progress. Big captures and files on a network drive will not scrub smoothly until it is ready, and you can cancel it and play the original instead.

**Export failed.** It checks free space before starting and will tell you if there is not room, so start there. Hardware encoder failures fall back to the CPU on their own. If it keeps failing, set the encoder to CPU in Settings.

## What it isn't

This is the last step, not the whole pipeline. It assumes your capture is finished. It will not deinterlace, fix field order, or straighten a stretched aspect ratio, and it does no capture-side work at all. Everyone's chain is different, and a wrong guess at that stage bakes into the file for good. Use the tools built for it.

It handles the light stuff at the end: denoise and sharpen a little, nudge the color, even out the volume. Final polish, not technical video work.

## Project status

I built this with AI for my own VHS workflow. It works on the captures and hardware I have tested, but other setups will find bugs I have not.

Report bugs, request features, or contribute fixes through [GitHub issues](https://github.com/90sCraig/vhs-commercial-cutter/issues). That is the only place I am tracking them.

## Building from source

FFmpeg and FFprobe are pulled in during `npm install` (through `ffmpeg-static` / `ffprobe-static`) and bundled into the build, so nobody downloading the app needs them.

```powershell
npm ci        # install the locked dependencies and bundled FFmpeg binaries
npm test      # run regression tests
npm start     # run it in dev
npm run dist  # build installer + portable into dist\
npm run pack  # unpacked app only (dist\win-unpacked)
```

### If the app won't start after installing

`npm install` runs `scripts/verify-electron.js` afterwards, which checks that
Electron's binary is actually there and unpacks it from the cached download if
it is not, so most of this should never reach you. It prints nothing when
everything is fine. The rest of this section is what it is protecting against,
and what to do if it reports that it cannot repair the install.

Two separate problems can leave you with an Electron that never unpacked. Both
end at the same misleading error, which sends you to reinstall — and
reinstalling does not fix either one:

```
Error: Electron failed to install correctly, please delete node_modules/electron and try installing again
```

Check what actually happened:

```powershell
Get-ChildItem node_modules\electron\dist | Measure-Object   # should be 19 items, not 1
```

**npm 11.17 and later block dependency install scripts by default.** Electron
unpacks its binary in a postinstall, so a blocked script means `npm install`
finishes suspiciously fast and leaves `dist\` empty. The approvals are
committed in this repo's `allowScripts` field, so a fresh clone is covered,
but they are pinned per version — bumping Electron needs them re-approved:

```powershell
npm approve-scripts electron ffmpeg-static electron-winstaller
```

**Node 26 breaks `extract-zip`, which Electron's installer uses.** The
extraction writes its first entry and then the promise never settles, so Node
empties its event loop and exits 0 with 1 of 19 files unpacked. Nothing fails
loudly and `npm install` reports success. Installing under a Node LTS avoids
it. To repair an install you already have, unpack the cached zip yourself with
`tar`, which ships with Windows 10 and later and handles zips fine:

```powershell
$zip = (Get-ChildItem "$env:LOCALAPPDATA\electron\Cache" -Recurse -Filter '*win32-x64.zip' |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
Remove-Item -Recurse -Force node_modules\electron\dist
New-Item -ItemType Directory node_modules\electron\dist | Out-Null
tar -xf $zip -C node_modules\electron\dist
Set-Content node_modules\electron\path.txt 'electron.exe' -NoNewline
```

## Releasing an update

The installed app checks GitHub releases on launch and tells the user when a new version is out. Nothing installs without them saying yes. To put one out:

```powershell
npm run release -- patch   # 0.2.1 → 0.2.2: bump, build, publish
npm run release -- minor   # 0.2.1 → 0.3.0
npm run release            # release the current version as-is
```

You'll need the GitHub CLI (`gh auth login`). Before publishing, update the changelog, run the tests, commit all release changes (including the version and lockfile), and push that commit. The release tag must point to that exact commit.

## Tech

Electron, FFmpeg (bundled), electron-builder. No native modules. The app drives FFmpeg as a subprocess.

Themes are CSS custom properties. `renderer/brand/themes.css` and `themes.json` are
generated by `node scripts/build-themes.js` from the palette anchors in that script —
edit the anchors, not the CSS. The generator solves each theme's ink ladder against
its own panel to hit the contrast floors, and `tests/themes.test.js` re-checks the
committed CSS and fails if it has drifted from the generator.

## License

[MIT](LICENSE). Bundles FFmpeg (GPL v3, run as a separate process). See [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
