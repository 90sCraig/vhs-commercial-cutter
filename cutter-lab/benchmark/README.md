# Cutter Lab actual-pipeline baseline

`baseline.py` runs the existing release binary as `cutter-lab VIDEO --scan` with CPU defaults. It scores the final, unedited `keep: true` suggestions, not hints, accepted alternatives, edited exports, or the old Rust `--benchmark` replay. Nothing is uploaded.

## Build and run

Requirements: Linux, Python 3.11+ (stdlib only), FFmpeg and ffprobe on `PATH`, and a release build of Cutter Lab. From `cutter-lab/benchmark/`:

```sh
mkdir -p .build
CARGO_TARGET_DIR="$PWD/.build" TMPDIR="$PWD/.build" \
  cargo build --locked --release --manifest-path ../Cargo.toml
python3 -B baseline.py --binary .build/release/cutter-lab \
  --manifest /private/qa/cohort.json --output /private/qa/baseline-001
```

Use a private parent directory that already exists and a new output directory for each run. Keep real media, manifests, logs, receipts, and reports outside the checkout. Use authorized transfers and keep sealed holdouts out of this run unless separately approved. Save the source revision and any build flags with your private run notes. The report pins the manifest, source bytes and binary with SHA-256 and records FFmpeg/ffprobe versions, Python, platform, and receipt source IDs. Compare runs on the same cohort, clock, toolchain and machine, with consistent system load.

### Manifest (schema 1)

One entry per distinct whole original transfer. Below is one example entry, not a complete real cohort. Replace the sample hash with the media file's lowercase `sha256sum` and `duration_s` with ffprobe format duration, as a JSON number. `source` is absolute or relative to the manifest. Label on the original capture clock (seconds from zero); `wanted` is what the editorial job wants in the export, including any agreed promos, IDs and bumpers; `unwanted` is verified not wanted. Both lists are required (either can be empty). Use ordered, non-overlapping half-open intervals `[start,end)`. Conflicting labels are rejected, not settled automatically.

```json
{
  "schema": 1,
  "tapes": [{
    "id": "tape-a",
    "source": "media/a.mkv",
    "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
    "duration_s": 1800.0,
    "complete_capture": true,
    "wanted": [[300, 360]],
    "unwanted": [[0, 300], [360, 1800]]
  }]
}
```

- `--mode real` (default): at least five distinct complete tapes, every tape fully labeled. The runner refuses the entire cohort if any tape is missing, incomplete, duplicated, unreadable, or has an invalid scan or annotation. Use different transfers across broadcasts/genres, not slices or re-encodes of the same recording. IDs, paths, and identical bytes are checked; the operator must attest to original-tape identity and completeness. Byte checks cannot establish editorial validity or identify re-encodes of the same tape.
- `--mode partial`: same five-tape gate and complete **scans**, but annotation gaps are **unknown**, not unwanted. The report is explicitly labeled **labeled spans only / not full-tape accuracy**. Do not compare it to a fully labeled score as though the denominators were the same.
- `--mode synthetic`: only for generated fixtures, minimum one file; it never reports real accuracy.

### What the run verifies and measures

Each tape starts in a newly created working directory so there are no scanner windows, saved edits, or preferences to inherit. The second invocation uses the same directory. CPU v14 receipts must agree with independent ffprobe duration, the scanner's expected ordered 600-second owned windows (120 seconds first on sources longer than 900 seconds) plus their 75-second measurement overlaps, and the final suggestions file. The harness allows 1 ms clock agreement and up to one 10-fps terminal sample plus 1 ms for the measured-window/segment end; it does not pad selected intervals to EOF. Cold must reuse zero windows, cached must reuse all, and windows and suggestions must be identical. The harness publishes `report.json` only after every tape passes. On failure, keep logs for diagnosis and pick a new output directory for a clean retry. Coverage is what this receipt and ffprobe can establish; it is not a frame-by-frame audit of timestamps or damaged media.

The report contains each tape's end-to-end elapsed seconds (including process startup and the scanner's probe), `elapsed_over_duration` (smaller is faster; 1 is real time), scanner-internal wall seconds, peak RSS in KiB, and window counts. Pooled elapsed ratios divide summed elapsed by summed capture duration; pooled RSS is the maximum of the per-invocation peaks. Linux `wait4` peak RSS is a high-water mark, not summed concurrent scanner/FFmpeg memory. Cold means **empty scanner cache**, not an OS-cache flush; preflight hashes read the sources. Cached runs reapply decisions and may still make media probes; they are not guaranteed decode-free. Keep hardware and workloads fixed when comparing timing.

### How scores are counted

- `tp_s`: selected wanted time. `fp_s`: selected unwanted time. `fn_s`: unselected wanted time. Precision, recall and F1 are ratios from these durations; denominator zero is JSON `null`. `unknown_s` and `selected_unknown_s` are reported separately, never used as negatives. Cohort metrics pool seconds, not per-tape percentages.
- A wanted break is a contiguous wanted interval after merging adjacent labels. A **missed complete break** has zero positive-length selected overlap and both boundaries have directly adjacent known unwanted time or lie at the source endpoint. A **false break** is a contiguous selection wholly in verified unwanted time; a selection without wanted overlap that touches unknown by positive duration is unclassified as an event, even though its verified unwanted seconds count as FP. `internal_selection_gaps` counts separations between distinct selections overlapping each wanted break.
- For each overlapping wanted break, start/end errors in seconds are the outside edges of its first/last overlapping selections minus the corresponding reference edge. Negative means early; positive means late. Score an edge only if the truth edge is bounded and the prediction edge neither touches nor crosses unknown on the way to it. Missed breaks have no edge errors; fragmented predictions can have accurate outer edges but still count internal gaps. A single selection spanning multiple wanted breaks is compared separately to each. Reports include per-break errors and pooled count, signed mean, absolute mean and max absolute error by edge.
- **Manual queue** matches the default editor break grouping for adjacent kept rows (`abs(gap) < 1e-6`): total breaks and rows, plus breaks and rows with unconfirmed selections. No saved/skipped decisions are loaded. A pending break is counted once even if several rows need review. For duration and break scoring, mathematically touching intervals alone are merged; no unlabeled sliver becomes known from the UI epsilon. Queue counts are workload proxies, not operator time or a guarantee that unselected material needs no review.

## Reproduce the generated smoke and scoring tests

Boundary summaries also report median absolute error. `complete_breaks_recovered` counts fully bounded wanted breaks entirely covered by one contiguous selection. Overrun still counts against precision; a gap anywhere in a break prevents complete recovery.

```sh
python3 -B -m unittest -v
mkdir -p .smoke
ffmpeg -v error -nostdin -y \
  -f lavfi -i 'testsrc2=size=160x120:rate=10' \
  -f lavfi -i 'anullsrc=r=8000:cl=mono' \
  -t 605 -c:v libx264 -threads 2 -preset ultrafast -pix_fmt yuv420p \
  -c:a aac .smoke/fixture.mp4
python3 -B baseline.py --mode synthetic --binary .build/release/cutter-lab \
  --manifest synthetic-manifest.json --output .smoke/run-001
```

This uses generated video and silence, crosses a scanner window boundary, and deliberately includes both annotated and unknown regions. Expected plumbing checks: two windows, 0 cold hits, 2 cached hits, identical suggestions, and 505 seconds unknown. The labels are arbitrary; the score is not detector-quality evidence. Use a new `--output` on each rerun. `.build/` and `.smoke*` are ignored.
