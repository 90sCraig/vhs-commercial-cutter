use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_EXPORT: AtomicU64 = AtomicU64::new(0);

fn run(command: &mut Command, what: &str) -> Result<Output, String> {
    let output = command.output().map_err(|err| format!("{what}: {err}"))?;
    if output.status.success() {
        Ok(output)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("{what} ({}): {}", output.status, stderr.trim()))
    }
}

fn source_path(path: &str) -> Result<PathBuf, String> {
    let path = fs::canonicalize(path).map_err(|err| format!("Open source: {err}"))?;
    if !path.is_file() {
        return Err("Source must be a local file".into());
    }
    Ok(path)
}

fn ffmpeg() -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-xerror",
        "-abort_on",
        "empty_output_stream",
        "-filter_threads",
        "2",
        "-filter_complex_threads",
        "2",
    ]);
    cmd
}

fn ffprobe(path: &Path) -> Command {
    let mut cmd = Command::new("ffprobe");
    cmd.args(["-v", "error", "-protocol_whitelist", "file", "-i"])
        .arg(path);
    cmd
}

fn input(cmd: &mut Command, source: &Path, start: f64, duration: f64) {
    // Input seeking with transcoding uses FFmpeg's default accurate seek:
    // it decodes and discards the lead-in from the preceding seek point.
    cmd.args([
        "-ss",
        &format!("{start:.6}"),
        "-t",
        &format!("{duration:.6}"),
    ]);
    cmd.args(["-threads", "2", "-protocol_whitelist", "file", "-i"])
        .arg(source);
}

fn encode(cmd: &mut Command, preset: &str, crf: &str) {
    cmd.args([
        "-c:v",
        "libx264",
        "-threads:v",
        "2",
        "-preset",
        preset,
        "-crf",
        crf,
        "-pix_fmt",
        "yuv420p",
        "-fps_mode",
        "vfr",
        "-c:a",
        "aac",
        "-b:a",
        "160k",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-f",
        "mp4",
    ]);
}

struct Staging {
    dir: PathBuf,
    segments: usize,
    manifest: bool,
    video: bool,
}

fn segment_name(index: usize) -> String {
    format!("cut-{index}.mov")
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.video {
            let _ = fs::remove_file(self.dir.join("video.mp4"));
        }
        if self.manifest {
            let _ = fs::remove_file(self.dir.join("cuts.ffconcat"));
        }
        for index in 0..self.segments {
            let _ = fs::remove_file(self.dir.join(segment_name(index)));
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

fn stage(dir: &Path) -> Result<(Staging, PathBuf), String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| format!("Name export: {err}"))?
        .as_nanos();
    loop {
        let seq = NEXT_EXPORT.fetch_add(1, Ordering::Relaxed);
        let name = format!("export-{stamp}-{}-{seq}", std::process::id());
        let staging = dir.join(format!(".{name}"));
        let final_path = dir.join(format!("{name}.mp4"));
        match fs::create_dir(&staging) {
            Ok(()) => {
                return Ok((
                    Staging {
                        dir: staging,
                        segments: 0,
                        manifest: false,
                        video: false,
                    },
                    final_path,
                ));
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("Create export staging directory: {err}")),
        }
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn rename_no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::ffi::{CString, c_char, c_int, c_uint};
    use std::os::unix::ffi::OsStrExt;

    unsafe extern "C" {
        fn renameat2(
            olddirfd: c_int,
            oldpath: *const c_char,
            newdirfd: c_int,
            newpath: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }
    const AT_FDCWD: c_int = -100;
    const RENAME_NOREPLACE: c_uint = 1;
    let source = CString::new(source.as_os_str().as_bytes())?;
    let destination = CString::new(destination.as_os_str().as_bytes())?;
    // SAFETY: both path pointers are NUL-terminated and live for the call.
    let result = unsafe {
        renameat2(
            AT_FDCWD,
            source.as_ptr(),
            AT_FDCWD,
            destination.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn rename_no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
        let mut wide: Vec<_> = path.as_os_str().encode_wide().collect();
        if wide.contains(&0) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in path"));
        }
        wide.push(0);
        Ok(wide)
    }
    let source = wide_path(source)?;
    let destination = wide_path(destination)?;
    // SAFETY: both paths are NUL-terminated and live for the call. Zero
    // flags forbid both overwriting and a cross-volume copy/delete move.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
fn rename_no_replace(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "atomic no-replace rename is unavailable on this target",
    ))
}

fn publish_with_link(
    source: &Path,
    destination: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match link(source, destination) {
        // Linux VFS returns EPERM when the filesystem has no link operation
        // (including exFAT); Windows FAT may return ERROR_INVALID_FUNCTION.
        Err(err)
            if err.kind() == io::ErrorKind::Unsupported
                || (cfg!(any(target_os = "linux", windows)) && err.raw_os_error() == Some(1)) =>
        {
            rename_no_replace(source, destination)
        }
        result => result,
    }
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split('|')
        .filter_map(|s| s.split_once('='))
        .find_map(|(name, value)| if name == key { Some(value) } else { None })
}

fn number(value: Option<&str>) -> Option<f64> {
    value?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
}

fn verify_export(dir: &Path, audio: bool, duration: f64, cuts: usize) -> Result<(), String> {
    let output = run(
        ffprobe(Path::new("video.mp4")).current_dir(dir).args([
            "-count_packets",
            "-show_entries",
            "stream=codec_type,codec_name,nb_read_packets,avg_frame_rate,duration",
            "-of",
            "compact",
        ]),
        "Verify export with ffprobe",
    )?;
    let report = String::from_utf8_lossy(&output.stdout);
    let mut video = None;
    let mut audio_duration = None;
    for line in report.lines() {
        match field(line, "codec_type") {
            Some("video")
                if field(line, "codec_name") == Some("h264")
                    && number(field(line, "nb_read_packets")).unwrap_or(0.0) >= cuts as f64 =>
            {
                video = Some(line)
            }
            Some("audio")
                if field(line, "codec_name") == Some("aac")
                    && number(field(line, "nb_read_packets")).is_some() =>
            {
                audio_duration = number(field(line, "duration"));
            }
            _ => {}
        }
    }
    let video =
        video.ok_or("Export contains too few H.264 video packets for the requested cuts")?;
    if audio != audio_duration.is_some() {
        return Err("Export audio did not match the source".into());
    }
    if let Some(actual) = audio_duration
        && (actual - duration).abs() > 0.025
    {
        return Err(format!(
            "Export audio duration {actual:.3}s does not match {duration:.3}s of cuts"
        ));
    }
    let actual = number(field(video, "duration")).ok_or("Export has no positive video duration")?;
    let frame_period = field(video, "avg_frame_rate")
        .and_then(|rate| rate.split_once('/'))
        .and_then(|(num, den)| Some(number(Some(den))? / number(Some(num))?))
        .unwrap_or(0.04);
    // An arbitrary cut cannot split a decoded video frame; allow frame
    // quantization at both boundaries plus a small AAC/muxer allowance.
    let tolerance = cuts as f64 * (2.0 * frame_period).max(0.04) + 0.05;
    if (actual - duration).abs() > tolerance {
        return Err(format!(
            "Export duration {actual:.3}s does not match {duration:.3}s of cuts"
        ));
    }
    Ok(())
}

const CLOCK: i64 = 1_000_000;
const AUDIO_RATE: i64 = 48_000;

fn micros(seconds: f64) -> i64 {
    (seconds * CLOCK as f64).round() as i64
}

fn samples(us: i64) -> i64 {
    ((us as i128 * AUDIO_RATE as i128 + CLOCK as i128 / 2) / CLOCK as i128) as i64
}

fn encode_cut(
    dir: &Path,
    source: &Path,
    name: &str,
    start: i64,
    end: i64,
    audio: bool,
    length: i64,
) -> Result<(), String> {
    let mut cmd = ffmpeg();
    // Seek near the cut, keep the source's normalized timestamps, then trim
    // both endpoints explicitly. In particular, decoder reordering cannot
    // leak the frame at the out point (as it can with input -t alone).
    cmd.current_dir(dir)
        .args(["-y", "-copyts", "-start_at_zero", "-noaccurate_seek", "-ss"])
        .arg(format!("{:.6}", start as f64 / CLOCK as f64))
        .args(["-threads", "2", "-protocol_whitelist", "file", "-i"])
        .arg(source)
        .args(["-map", "0:V:0", "-vf"])
        .arg(format!("settb=AVTB,trim=start_pts={start}:end_pts={end},setpts=PTS-{start},scale=ceil(iw/2)*2:ceil(ih/2)*2"));
    if audio {
        let first = samples(start);
        let last = samples(end);
        cmd.args(["-map", "0:a:0", "-af"])
            .arg(format!("aresample={AUDIO_RATE},atrim=start_pts={first}:end_pts={last},asetpts=PTS-{first},aresample=async=1:first_pts=0,apad,atrim=end_sample={length},asetpts=N/SR/TB"));
    } else {
        // Anchor the MOV start at zero even when the first video frame
        // follows the in point. The final mux drops this clock track.
        cmd.arg("-filter_complex")
            .arg(format!(
                "anullsrc=r={AUDIO_RATE}:cl=mono,atrim=end_sample={length}[clock]"
            ))
            .args(["-map", "[clock]"]);
    }
    // Closed, non-reordered H.264 cuts can be stream-copied at arbitrary
    // seams. PCM avoids introducing an AAC priming/padding gap per cut.
    run(
        cmd.args([
            "-c:v",
            "libx264",
            "-threads:v",
            "2",
            "-c:a",
            "pcm_s16le",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-bf",
            "0",
            "-fps_mode",
            "vfr",
            "-enc_time_base:v",
            "1:1000000",
            "-video_track_timescale",
            "1000000",
            "-movie_timescale",
            "1000000",
            "-use_editlist",
            "1",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-write_tmcd",
            "0",
            "-f",
            "mov",
        ])
        .arg(name),
        "Encode cut with ffmpeg",
    )?;
    Ok(())
}

/// Encode the given source intervals in caller order and return the new MP4 path.
/// Ranges use half-open `[start, end)` times in seconds on the original source.
pub fn export(path: &str, dir: &Path, ranges: &[(f64, f64)]) -> Result<String, String> {
    if ranges.is_empty() {
        return Err("At least one export range is required".into());
    }
    let mut duration = 0.0;
    for (i, &(start, end)) in ranges.iter().enumerate() {
        if !start.is_finite()
            || !end.is_finite()
            || start < 0.0
            || end >= 9e12
            || end - start < 0.000001
        {
            return Err(format!("Invalid export range {}", i + 1));
        }
        duration += end - start;
    }
    if duration >= 9e12 {
        return Err("Export duration exceeds the output clock".into());
    }
    let source = source_path(path)?;
    let dir = fs::canonicalize(dir).map_err(|err| format!("Open export directory: {err}"))?;
    if dir.to_str().is_none() {
        return Err("Export directory path is not UTF-8".into());
    }
    let audio_probe = run(
        ffprobe(&source).args([
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
        ]),
        "Probe source audio with ffprobe",
    )?;
    let audio = !audio_probe.stdout.is_empty();
    let (mut staging, final_path) = stage(&dir)?;
    let temp = staging.dir.join("video.mp4");
    let manifest = fs::File::create_new(staging.dir.join("cuts.ffconcat"))
        .map_err(|err| format!("Create cut manifest: {err}"))?;
    staging.manifest = true;
    let mut manifest = BufWriter::new(manifest);
    let manifest_error = |err| format!("Write cut manifest: {err}");
    writeln!(manifest, "ffconcat version 1.0").map_err(manifest_error)?;
    let mut elapsed = 0.0;
    let mut offset = 0;
    for (i, &(start, end)) in ranges.iter().enumerate() {
        elapsed += end - start;
        // Round cumulative offsets rather than each cut length independently.
        // Align audio joins to actual sample boundaries to prevent drift.
        let next = if audio {
            let sample = samples(micros(elapsed));
            ((sample as i128 * CLOCK as i128 + AUDIO_RATE as i128 / 2) / AUDIO_RATE as i128) as i64
        } else {
            micros(elapsed)
        };
        let length = samples(next) - samples(offset);
        if next <= offset || (audio && length == 0) {
            return Err(format!(
                "Export range {} is too short for the output clock",
                i + 1
            ));
        }
        let name = segment_name(i);
        fs::File::create_new(staging.dir.join(&name))
            .map_err(|err| format!("Reserve export range {}: {err}", i + 1))?;
        staging.segments = i + 1; // Also remove partial output on failure.
        encode_cut(
            &staging.dir,
            &source,
            &name,
            micros(start),
            micros(end),
            audio,
            length.max(1),
        )
        .map_err(|err| format!("Export range {}: {err}", i + 1))?;
        // Only generated, safe ASCII basenames enter the concat script;
        // the parent path may contain spaces, apostrophes or Windows slashes.
        writeln!(manifest, "file {name}\nduration {}us", next - offset).map_err(manifest_error)?;
        offset = next;
    }
    manifest.flush().map_err(manifest_error)?;
    drop(manifest);

    let mut cmd = ffmpeg();
    cmd.current_dir(&staging.dir).args([
        "-y",
        "-copyts",
        "-protocol_whitelist",
        "file",
        "-f",
        "concat",
        "-safe",
        "1",
        "-i",
        "cuts.ffconcat",
        "-map",
        "0:v:0",
        "-c:v",
        "copy",
        "-video_track_timescale",
        "1000000",
        "-movie_timescale",
        "1000000",
        "-use_editlist",
        "1",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-write_tmcd",
        "0",
    ]);
    if audio {
        cmd.args(["-map", "0:a:0", "-c:a", "aac", "-b:a", "160k"]);
    }
    fs::File::create_new(&temp).map_err(|err| format!("Reserve export output: {err}"))?;
    staging.video = true;
    run(
        cmd.args(["-movflags", "+faststart", "-f", "mp4", "video.mp4"]),
        "Join export with ffmpeg",
    )?;
    verify_export(&staging.dir, audio, duration, ranges.len())?;
    // Publish the verified file atomically without replacing any existing path.
    publish_with_link(&temp, &final_path, |source, dest| {
        fs::hard_link(source, dest)
    })
    .map_err(|err| format!("Publish export: {err}"))?;
    Ok(final_path
        .to_str()
        .expect("UTF-8 directory and filename")
        .to_owned())
}

/// Encode a preview starting at `t`, up to eight seconds if the source ends sooner.
pub fn clip(path: &str, t: f64) -> Result<Vec<u8>, String> {
    if !t.is_finite() || !(0.0..9e12).contains(&t) {
        return Err("Invalid preview start time".into());
    }
    let source = source_path(path)?;
    let mut cmd = ffmpeg();
    cmd.arg("-n");
    input(&mut cmd, &source, t, 8.0);
    cmd.args([
        "-map",
        "0:V:0",
        "-map",
        "0:a:0?",
        "-vf",
        "scale=2*max(1\\,round(240*dar)):480",
        "-t",
        "8",
        "-bf",
        "0",
    ]);
    encode(&mut cmd, "veryfast", "24");
    let output = run(
        cmd.args([
            "-movflags",
            "+empty_moov+default_base_moof+frag_keyframe",
            "pipe:1",
        ]),
        "Encode preview with ffmpeg",
    )?;
    if output.stdout.get(4..8) != Some(b"ftyp") {
        return Err("Preview does not contain an MP4 header".into());
    }
    Ok(output.stdout)
}

#[cfg(all(test, any(windows, all(target_os = "linux", target_env = "gnu"))))]
mod tests {
    use super::*;

    struct TestDir(Staging);

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0.dir);
        }
    }

    fn staged_output() -> (TestDir, Staging, PathBuf, PathBuf) {
        let root = fs::canonicalize(std::env::temp_dir()).unwrap();
        let (outer, _) = stage(&root).unwrap();
        let outer = TestDir(outer);
        let (mut staging, destination) = stage(&outer.0.dir).unwrap();
        let source = staging.dir.join("video.mp4");
        fs::write(&source, b"verified output").unwrap();
        staging.video = true;
        fs::write(staging.dir.join("cuts.ffconcat"), b"manifest").unwrap();
        staging.manifest = true;
        fs::write(staging.dir.join(segment_name(0)), b"cut").unwrap();
        staging.segments = 1;
        (outer, staging, source, destination)
    }

    fn unsupported_link(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[test]
    fn publishes_without_hard_links_and_cleans_staging() {
        let (_outer, staging, source, destination) = staged_output();
        // EPERM on Linux and ERROR_INVALID_FUNCTION on Windows.
        publish_with_link(&source, &destination, |_, _| {
            Err(io::Error::from_raw_os_error(1))
        })
        .unwrap();
        assert!(!source.exists());
        let staged_dir = staging.dir.clone();
        drop(staging);
        assert!(!staged_dir.exists());
        assert_eq!(fs::read(destination).unwrap(), b"verified output");
    }

    #[test]
    fn fallback_preserves_an_existing_destination() {
        let (_outer, staging, source, destination) = staged_output();
        fs::write(&destination, b"existing file").unwrap();
        let err = publish_with_link(&source, &destination, unsupported_link).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&source).unwrap(), b"verified output");
        let staged_dir = staging.dir.clone();
        drop(staging);
        assert!(!staged_dir.exists());
        assert_eq!(fs::read(destination).unwrap(), b"existing file");
    }

    #[test]
    fn failed_fallback_cleans_incomplete_staging_without_publishing() {
        let (outer, staging, source, destination) = staged_output();
        let destination = destination.join("missing-parent.mp4");
        let err = publish_with_link(&source, &destination, unsupported_link).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        drop(staging);
        assert!(fs::read_dir(&outer.0.dir).unwrap().next().is_none());
    }

    #[test]
    fn other_link_failures_do_not_rename() {
        let (outer, staging, source, destination) = staged_output();
        for kind in [
            io::ErrorKind::AlreadyExists,
            io::ErrorKind::PermissionDenied,
        ] {
            let err =
                publish_with_link(&source, &destination, |_, _| Err(kind.into())).unwrap_err();
            assert_eq!(err.kind(), kind);
            assert!(source.is_file());
            assert!(!destination.exists());
        }
        drop(staging);
        assert!(fs::read_dir(&outer.0.dir).unwrap().next().is_none());
    }
}
