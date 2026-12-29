// Conservative commercial-break candidates from FFmpeg measurements, not content recognition.
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

const FPS: f64 = 10.0;
const SPOT_LENGTHS: [f64; 6] = [10.0, 15.0, 20.0, 30.0, 45.0, 60.0];

#[derive(Default)]
struct Measurements {
    black: Vec<(f64, f64)>,
    silence: Vec<(f64, f64)>,
    scenes: Vec<(f64, f64)>, // time, score
    frames: u64,
    pictures: Vec<[u64; 10]>,
    silence_start: Option<f64>,
}

fn number(line: &str, key: &str) -> Option<f64> {
    line.split_once(key)?
        .1
        .split(|c: char| c.is_whitespace() || c == ',')
        .find(|s| !s.is_empty())?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

impl Measurements {
    fn ingest(&mut self, line: &str) {
        if line.contains("black_start:") {
            if let (Some(a), Some(b)) = (number(line, "black_start:"), number(line, "black_end:")) {
                self.black.push((a, b));
            }
        } else if line.contains("silence_start:") || line.contains("silence_end:") {
            if let Some(a) = number(line, "silence_start:") {
                self.silence_start = Some(a);
            }
            if let (Some(a), Some(b)) = (self.silence_start, number(line, "silence_end:")) {
                self.silence.push((a, b));
                self.silence_start = None;
            }
        } else if line.contains("lavfi.scd.time:") {
            if let (Some(t), Some(s)) = (
                number(line, "lavfi.scd.time:"),
                number(line, "lavfi.scd.score:"),
            ) {
                self.scenes.push((t, s));
            }
        } else if let Some(n) = line
            .strip_prefix("frame=")
            .and_then(|s| s.trim().parse().ok())
        {
            self.frames = n;
        }
    }
}

fn measure(path: &Path, start: f64, duration: f64) -> Result<Measurements, String> {
    let mut cmd = Command::new("ffmpeg");
    if std::env::var_os("CUTTER_NVDEC").is_some() {
        cmd.args(["-hwaccel", "cuda"]);
    }
    let mut child = cmd
        .args(["-hide_banner", "-nostdin", "-nostats", "-loglevel", "info", "-filter_threads", "1", "-threads", "4"])
        // Input-side duration bounds decoding, not just the output muxer. Keep timestamps
        // relative to the accurate input seek so video and audio share one timebase.
        .args(["-ss", &format!("{start:.6}"), "-t", &format!("{duration:.6}"), "-protocol_whitelist", "file", "-i"])
        .arg(path)
        .args(["-filter_complex_threads","1","-filter_complex","[0:V:0]fps=10:round=up:eof_action=pass,scale=96:72,crop=84:64,format=yuv420p,blackdetect=d=0.09:pic_th=0.96:pix_th=0.10,scdet=threshold=7,split[base][extra];[extra]select='not(mod(n,5))',extractplanes=y[pics]","-map","[base]","-map","0:a:0?","-sn","-dn","-af","aresample=8000,silencedetect=n=-28dB:d=0.20","-progress","pipe:2","-f","null","-","-map","[pics]","-fps_mode","passthrough","-threads","1","-c:v","rawvideo","-f","rawvideo","pipe:1"])
        .env("AV_LOG_FORCE_NOCOLOR", "1")
        .stdin(Stdio::null()).stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start FFmpeg: {e}"))?;

    let mut reader = BufReader::new(child.stderr.take().expect("piped FFmpeg stderr"));
    let stream = child.stdout.take().unwrap();
    let task = std::thread::spawn(move || super::picture::sample(stream));
    let mut data = Measurements::default();
    let mut recent = VecDeque::new();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&bytes);
                let line = line.trim();
                data.ingest(line);
                if !line.is_empty() && !line.contains('=') {
                    if recent.len() == 4 {
                        recent.pop_front();
                    }
                    recent.push_back(line.chars().take(300).collect::<String>());
                }
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("could not read FFmpeg measurements: {e}"));
            }
        }
    }
    let status = child
        .wait()
        .map_err(|e| format!("could not wait for FFmpeg: {e}"))?;
    if !status.success() {
        return Err(format!(
            "FFmpeg failed ({status}): {}",
            recent.into_iter().collect::<Vec<_>>().join("; ")
        ));
    }
    data.pictures = task.join().map_err(|_| "picture indexing failed")??;
    if data.pictures.len() as u64 != data.frames.div_ceil(5) {
        return Err(format!(
            "Incomplete picture pass: {} / {}",
            data.pictures.len(),
            data.frames
        ));
    }
    if data.frames == 0 {
        return Err("FFmpeg decoded no video within the requested window".into());
    }
    Ok(data)
}

#[derive(Clone, Copy, Debug)]
struct Join {
    time: f64,
    strength: u8, // 1: scene only; 2: black; 3: silence + scene; 4: black + silence
}

fn joins(mut data: Measurements, end: f64) -> Vec<Join> {
    if let Some(a) = data.silence_start {
        data.silence.push((a, end));
    }
    data.black.sort_by(|a, b| a.0.total_cmp(&b.0));
    data.silence.sort_by(|a, b| a.0.total_cmp(&b.0));
    data.scenes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut result = Vec::new();
    for &(a, b) in &data.black {
        // Do not mistake clipping at either end of the scan or extended darkness for a join.
        if a <= 0.05 || b >= end - 0.11 || b - a > 2.5 {
            continue;
        }
        let i = data.silence.partition_point(|&(_, stop)| stop < a - 0.2);
        let quiet = data.silence[i..]
            .iter()
            .take_while(|&&(start, _)| start <= b + 0.2)
            .any(|&(start, stop)| stop - start <= 3.0);
        result.push(Join {
            time: (a + b) / 2.0,
            strength: if quiet { 4 } else { 2 },
        });
    }
    for &(a, b) in &data.silence {
        if a <= 0.05 || b >= end - 0.11 || b - a > 3.0 {
            continue;
        }
        let i = data.scenes.partition_point(|&(t, _)| t < a - 0.2);
        if let Some(&(t, _)) = data.scenes[i..]
            .iter()
            .take_while(|&&(t, _)| t <= b + 0.2)
            .max_by(|a, b| a.1.total_cmp(&b.1))
        {
            result.push(Join {
                time: t,
                strength: 3,
            });
        }
    }
    for (time, score) in data.scenes {
        if score >= 14.0 && time > 0.35 && time < end - 0.35 {
            result.push(Join { time, strength: 1 });
        }
    }
    result.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut merged: Vec<Join> = Vec::new();
    for j in result {
        if let Some(last) = merged.last_mut().filter(|last| j.time - last.time <= 0.65) {
            if j.strength > last.strength {
                *last = j;
            }
        } else {
            merged.push(j);
        }
    }
    merged
}

fn spot_error(seconds: f64) -> f64 {
    SPOT_LENGTHS
        .iter()
        .map(|s| (seconds - s).abs())
        .fold(f64::INFINITY, f64::min)
}

// From the end of the window, choose spot edges that can continue a timed chain.
// A scene-only join is never permitted to bridge over a stronger splice.
fn chains(joins: &[Join], scene_only: bool) -> Vec<Option<(usize, usize, usize)>> {
    // Each link holds the next join, total spots, and hard joins after this join.
    let mut best: Vec<Option<(usize, usize, usize)>> = vec![None; joins.len()];
    for (i, a) in joins.iter().enumerate().rev() {
        let first = joins.partition_point(|j| j.time < a.time + 8.5);
        // Prefer a complete clocked spot to two apparent half-spots. A flash
        // or quiet shot inside an ad is weaker than bookending black gaps.
        if !scene_only && matches!(a.strength, 2 | 4) {
            let mut chosen = None;
            for (j, b) in joins
                .iter()
                .enumerate()
                .skip(i + 1)
                .take_while(|(_, b)| b.time - a.time <= 31.25)
            {
                let len = b.time - a.time;
                if matches!(b.strength, 2 | 4)
                    && len >= 8.75
                    && spot_error(len) <= 1.25
                    && (b.strength == 4 || a.strength == 4 || j == i + 1)
                {
                    chosen = Some(j);
                    if len < 19.0 || len >= 28.75 {
                        break;
                    }
                }
                if b.strength == 4 {
                    break;
                }
            }
            if let Some(j) = chosen {
                let (_, n, h) = best[j].unwrap_or_default();
                best[i] = Some((j, n + 1, h + 1));
                continue;
            }
        }
        if joins[i + 1..first].iter().any(|j| j.strength >= 2) {
            continue;
        }
        let mut best_rank = 0.0;
        for (j, b) in joins
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, j)| j.time <= a.time + 61.5)
        {
            let err = spot_error(b.time - a.time);
            let hard = b.strength >= 2;
            let tolerance = if a.strength >= 2 && hard {
                1.5
            } else if scene_only {
                0.25
            } else {
                0.55
            };
            if err <= tolerance && (scene_only || hard || best[j].is_some()) {
                let (_, rest, hard_rest) = best[j].unwrap_or((0, 0, 0));
                let hard_count = hard_rest + usize::from(hard);
                let rank =
                    10.0 * (rest + 1) as f64 + 4.0 * hard_count as f64 + f64::from(b.strength)
                        - err;
                if rank > best_rank {
                    best_rank = rank;
                    best[i] = Some((j, rest + 1, hard_count));
                }
            }
            if hard {
                break;
            }
        }
    }
    best
}

#[derive(Debug)]
struct Segment {
    start: f64,
    end: f64,
    keep: bool,
    reason: &'static str,
    group: usize,
}

fn initial(joins: &[Join], end: f64) -> Vec<Segment> {
    let hard = chains(joins, false);
    let review = chains(joins, true);
    let mut candidates = Vec::new();
    let mut group = 0;
    let mut cursor = 0.0;
    let mut i = 0;
    let is_id = |a: Join, b: Join| {
        matches!(a.strength, 2 | 4)
            && matches!(b.strength, 2 | 4)
            && (2.0..=8.0).contains(&(b.time - a.time))
    };
    while i < joins.len() {
        let a = joins[i];
        let confirmed = matches!(a.strength, 2 | 4)
            && hard[i].is_some_and(|(_, n, h)| n >= 2 && h >= 2 && h >= (n + 1) / 2);
        let links = if confirmed { &hard } else { &review };
        if a.time < cursor || (!confirmed && !review[i].is_some_and(|(_, n, _)| n >= 3)) {
            i += 1;
            continue;
        }
        // Don't let an earlier review-only chain consume a stronger break start.
        if !confirmed {
            let mut j = i;
            let mut overlaps = false;
            while let Some((k, _, _)) = links[j] {
                if joins[k].strength >= 2
                    && hard[k].is_some_and(|(_, n, h)| n >= 2 && h >= 2 && h >= (n + 1) / 2)
                {
                    overlaps = true;
                    break;
                }
                j = k;
            }
            if overlaps {
                i += 1;
                continue;
            }
        }
        group += 1;
        let mut push = |a: Join, b: Join, keep, reason| {
            candidates.push(Segment {
                start: a.time,
                end: b.time,
                keep,
                reason,
                group,
            })
        };
        if confirmed && i > 0 && joins[i - 1].time >= cursor && is_id(joins[i - 1], a) {
            push(joins[i - 1], a, false, "short_id_review");
        }
        let mut j = i;
        while let Some((k, _, _)) = links[j] {
            push(
                joins[j],
                joins[k],
                !confirmed,
                if confirmed {
                    "commercial_spot_cadence"
                } else {
                    "spot_cadence_review"
                },
            );
            j = k;
        }
        if confirmed && j + 1 < joins.len() && is_id(joins[j], joins[j + 1]) {
            push(joins[j], joins[j + 1], false, "short_id_review");
            j += 1;
        }
        cursor = joins[j].time;
        i = j; // The ending join may also begin a new chain.
    }
    let mut result = Vec::new();
    let mut cursor = 0.0;
    for segment in candidates {
        if segment.start > cursor {
            result.push(Segment {
                start: cursor,
                end: segment.start,
                keep: true,
                reason: "program",
                group: 0,
            });
        }
        cursor = segment.end;
        result.push(segment);
    }
    if end > cursor {
        result.push(Segment {
            start: cursor,
            end,
            keep: true,
            reason: "program",
            group: 0,
        });
    }
    result
}

fn partition(j: &[Join], end: f64) -> Vec<Segment> {
    initial(j, end)
}
// 'keep' inside Segment means retain PROGRAM (legacy ad remover polarity).
// Invert once, at the JSON boundary. Protect evidence on both sides of long dropouts.
fn improve(j: &[Join], end: f64, black: &[(f64, f64)], scenes: &[(f64, f64)]) -> Vec<Segment> {
    let mut rows = initial(j, end);
    let mut extra = vec![];
    let mut group = rows.iter().map(|x| x.group).max().unwrap_or(0);
    let hard: Vec<_> = j.iter().filter(|x| x.strength >= 2).collect();
    // Irregular fades can line up by accident. Require at least one accurate spot clock.
    for g in 1..=group {
        let block: Vec<_> = rows
            .iter()
            .filter(|s| s.group == g && s.reason == "commercial_spot_cadence")
            .collect();
        if block.len() >= 2
            && (block.iter().all(|s| spot_error(s.end - s.start) > 0.55)
                || (block
                    .iter()
                    .filter(|s| spot_error(s.end - s.start) > 0.8)
                    .count()
                    >= 2
                    && block.iter().skip(1).all(|s| {
                        !j.iter()
                            .any(|x| x.time == s.start && matches!(x.strength, 2 | 4))
                    })))
        {
            for s in rows.iter_mut().filter(|s| s.group == g) {
                s.reason = "irregular_review";
                s.keep = true;
            }
        }
    }
    // A burst of two precise 30s spots can have hard audio/scene cuts but no black.
    for a in hard.iter().filter(|a| a.strength == 3) {
        let Some(b) = hard
            .iter()
            .find(|x| (x.time - a.time - 30.).abs() < 0.38 && x.strength == 3)
        else {
            continue;
        };
        let Some(c) = hard
            .iter()
            .find(|x| (x.time - b.time - 30.).abs() < 0.38 && x.strength == 3)
        else {
            continue;
        };
        if hard
            .iter()
            .any(|x| x.time > a.time && x.time < c.time && x.strength == 4)
        {
            continue;
        }
        group += 1;
        extra.push((a.time, b.time, group, "paired_spots", false));
        extra.push((b.time, c.time, group, "paired_spots", false));
    }
    let dark: Vec<_> = hard
        .iter()
        .filter(|x| matches!(x.strength, 2 | 4))
        .collect();
    // A long ad sometimes has one or two dark frames inside the creative.
    // Require three substantial fades, with a second spot to anchor the long one.
    let fades: Vec<f64> = black
        .iter()
        .filter(|&&(a, b)| a > 0.05 && b < end - 0.11 && (0.25..=2.5).contains(&(b - a)))
        .map(|&(a, b)| (a + b) / 2.)
        .collect();
    for triple in fades.windows(3) {
        let (a, b, c) = (triple[0], triple[1], triple[2]);
        if (b - a - 60.).abs() < 1.
            && (c - b - 30.).abs() < 1.
            && rows
                .iter()
                .any(|s| s.reason == "program" && s.start <= a && s.end >= c)
        {
            group += 1;
            extra.push((a, b, group, "long_review", false));
            extra.push((b, c, group, "bookend_review", false));
            if c + 12. < end && !hard.iter().any(|x| x.time > c && x.time < c + 12.) {
                extra.push((c, c + 12., group, "open_tail_review", true));
            }
        }
    }
    for pair in dark.windows(2) {
        let (a, b) = (pair[0].time, pair[1].time);
        if (b - a - 30.).abs() < 0.38 || (b - a - 15.).abs() < 0.28 {
            group += 1;
            let gap = black
                .iter()
                .find(|&&(u, v)| v - u >= 4. && (2.0..=8.).contains(&(a - v)));
            if let Some(&(_, v)) = gap {
                extra.push((v, a, group, "gap_tag_review", false));
            }
            extra.push((a, b, group, "isolated_review", false));
        }
    }
    for s in rows
        .iter()
        .filter(|x| !x.keep && x.reason == "commercial_spot_cadence")
    {
        let a = s.end;
        if let Some(t) = dark.iter().map(|x| x.time).find(|t| {
            (3.5..=6.5).contains(&(t - a))
                && (spot_error(t - s.start) < 0.55 || s.end - s.start > 14.)
        }) {
            extra.push((a, t, s.group, "short_id_review", false));
        }
        // A nearly static promo slide after a break: first substantial change is the return to air.
        if let Some(&(t, _)) = scenes.iter().find(|&&(t, v)| t > a + 1. && v >= 7.)
            && (7.0..=27.0).contains(&(t - a))
            && rows
                .iter()
                .filter(|x| x.group == s.group && !x.keep)
                .count()
                >= 3
            && hard.iter().any(|x| x.time == a)
            && !hard.iter().any(|x| x.time > a && x.time < t)
        {
            extra.push((a, t, s.group, "slide_review", false));
        }
    }
    // Standard broadcast clocks tolerate an internal dip to black. Extend only an
    // existing run, using two supporting clock intervals, not arbitrary scene cuts.
    for row in rows.iter().filter(|s| s.reason == "program") {
        let (a, b) = (row.start, row.end);
        let dark_near = |t: f64| dark.iter().any(|x| (x.time - t).abs() <= 1.25);
        if dark_near(b) && dark_near(b + 30.5) && dark_near(b + 61.) {
            if let Some(t) = dark
                .iter()
                .map(|j| j.time)
                .find(|&t| t >= a && ((b - t) - 30.5).abs() < 0.85)
            {
                group += 1;
                extra.push((t, b, group, "bookend_review", false));
            }
        }
        if dark_near(a) && dark_near(a - 30.5) && dark_near(a - 61.) {
            if let Some(t) = dark
                .iter()
                .map(|j| j.time)
                .find(|&t| t <= b && ((t - a) - 30.5).abs() < 0.85)
            {
                group += 1;
                extra.push((a, t, group, "bookend_review", false));
            } else if dark_near(a - 91.5)
                && b - a > 12.
                && scenes.iter().any(|&(t, _)| t > a + 1. && t < a + 6.)
                && !scenes.iter().any(|&(t, _)| t >= a + 6. && t < a + 12.)
            {
                // A moving promo can settle into a still without a measurable return cut.
                // Surface a short handle for inspection, not an invented precise splice.
                group += 1;
                extra.push((a, a + 12., group, "open_tail_review", true));
            }
        }
    }
    for (a, b, g, r, skip) in extra {
        if let Some(i) = rows.iter().position(|s| {
            (s.reason == "program" || (s.reason == "spot_cadence_review" && r == "isolated_review"))
                && s.start <= a
                && s.end >= b
        }) {
            let s = rows.remove(i);
            let mut added = Vec::new();
            if s.start < a {
                added.push(Segment { end: a, ..s });
            }
            added.push(Segment {
                start: a,
                end: b,
                reason: r,
                group: g,
                keep: skip,
            });
            if b < s.end {
                added.push(Segment { start: b, ..s });
            }
            rows.splice(i..i, added);
        }
    }
    rows
}
// Recheck weak scene-only runs for a missing lead spot. Demand quiet black
// transitions on both ends and tight timing throughout, never timing alone.
pub fn bookends(path: &str, first: f64, last: f64) -> Option<f64> {
    let quiet = |at: f64| -> Option<f64> {
        let start = at - 1.5;
        if start < 0. {
            return None;
        }
        let data = measure(Path::new(path), start, 3.).ok()?;
        joins(data, 3.)
            .into_iter()
            .find(|j| j.strength == 4 && (j.time - 1.5).abs() < 0.45)
            .map(|j| start + j.time)
    };
    quiet(last)?;
    quiet(first - 30.)
}
fn framed_tail(path: &Path, start: f64, len: f64) -> Option<f64> {
    let out = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "3",
            "-filter_threads",
            "1",
            "-ss",
            &start.to_string(),
            "-t",
            &len.to_string(),
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(path)
        .args([
            "-an",
            "-map",
            "0:V:0",
            "-vf",
            "fps=4,scale=48:36,format=gray",
            "-frames:v",
            "168",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let frames: Vec<_> = out.stdout.chunks_exact(48 * 36).collect();
    for k in 3..=32 {
        let anchor = frames.get(k)?;
        let mut motion = 0;
        let mut stable = 0;
        for (j, f) in frames.iter().enumerate().skip(k + 1) {
            let (mut edge, mut inside, mut count, mut n) = (0, 0, 0, 0);
            for (i, (&a, &b)) in anchor.iter().zip(f.iter()).enumerate() {
                let dist = (i % 48).min(47 - i % 48).min(i / 48).min(35 - i / 48);
                if (1..4).contains(&dist) {
                    edge += a.abs_diff(b) as usize;
                    count += 1;
                }
                if dist >= 5 {
                    inside += a.abs_diff(b) as usize;
                    n += 1;
                }
            }
            if edge > count * 24 {
                if stable >= 36 && motion * 2 > stable && j + 3 < frames.len() {
                    return Some(j as f64 / 4.);
                }
                break;
            }
            if edge < count * 14 {
                stable += 1;
                if inside > n * 13 {
                    motion += 1
                }
            }
        }
    }
    None
}
pub fn scan(path: &str, start: f64, duration: f64) -> Result<String, String> {
    use std::fmt::Write;
    if !start.is_finite()
        || start < 0.0
        || !duration.is_finite()
        || duration <= 0.0
        || !(start + duration).is_finite()
        || start + duration <= start
    {
        return Err("scan requires a finite nonnegative start and finite positive duration".into());
    }
    if path.is_empty() {
        return Err("scan requires a local video path".into());
    }
    let path = Path::new(path);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("could not resolve video path: {e}"))?
            .join(path)
    };
    let mut data = measure(&path, start, duration)?;
    let pictures = std::mem::take(&mut data.pictures);
    let end = duration.min(data.frames as f64 / FPS);
    let scenes = data.scenes.clone();
    let black = data.black.clone();
    let mut points = joins(data, end);
    if std::env::var_os("CUTTER_TRACE").is_some() {
        for j in &points {
            eprint!("{:.2}:{} ", j.time, j.strength);
        }
        eprintln!();
    }
    let draft = partition(&points, end);
    // Refine only selected hard cuts near silence at original frame cadence.
    for j in points.iter_mut().filter(|j| {
        j.strength == 3
            && draft
                .iter()
                .any(|s| s.group != 0 && (s.start == j.time || s.end == j.time))
    }) {
        let from = (start + j.time - 0.35).max(0.0);
        if let Ok(out) = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-ss",
                &format!("{from:.6}"),
                "-t",
                "0.7",
                "-i",
            ])
            .arg(&path)
            .args(["-an", "-vf", "scale=240:-2,scdet=t=6", "-f", "null", "-"])
            .output()
        {
            let delta = |t: f64| (from + t - start - j.time).abs();
            if let Some(t) = String::from_utf8_lossy(&out.stderr)
                .lines()
                .filter_map(|l| number(l, "lavfi.scd.time:"))
                .filter(|&t| delta(t) < 0.14)
                .min_by(|&a, &b| delta(a).total_cmp(&delta(b)))
            {
                j.time = from + t - start;
            }
        }
    }
    let evidence = serde_json::json!([
        start,
        end,
        points
            .iter()
            .map(|p| (p.time, p.strength))
            .collect::<Vec<_>>(),
        black,
        scenes,
        pictures
    ]);
    let mut segments = improve(&points, end, &black, &scenes);
    // An animated bumper sometimes resolves to a fixed surround with moving footage.
    // Offer the surround separately; never assume it belongs in the compilation.
    for i in (1..segments.len()).rev() {
        if segments[i - 1].reason != "slide_review" || segments[i].reason != "program" {
            continue;
        }
        let at = segments[i].start;
        let len = (segments[i].end - at).min(42.);
        if len < 12. {
            continue;
        }
        if let Some(delta) = framed_tail(&path, start + at, len) {
            let group = segments[i - 1].group;
            segments[i].start = at + delta;
            segments.insert(
                i,
                Segment {
                    start: at,
                    end: at + delta,
                    group,
                    reason: "framed_sponsor_review",
                    keep: true,
                },
            );
        }
    }
    let mut json = String::from("[");
    for (i, s) in segments.iter().enumerate() {
        if i != 0 {
            json.push(',');
        }
        let _ = write!(
            json,
            "{{\"start\":{},\"end\":{},\"keep\":{},\"reason\":\"{}\",\"group\":{}}}",
            start + s.start,
            start + s.end,
            !s.keep,
            s.reason,
            s.group
        );
    }
    json.push(']');
    Ok(format!("[{json},{evidence}]"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_internal_dip_without_swallowing_a_short_tail() {
        let black = [(6.3, 6.9), (53.7, 53.8), (66.5, 67.), (97., 97.7)];
        let js = black.map(|(a, b)| Join {
            time: (a + b) / 2.,
            strength: 2,
        });
        let s = improve(&js, 115., &black, &[]);
        assert_eq!(s.iter().filter(|r| !r.keep).count(), 2);
        assert!(s.iter().any(|r| r.reason == "open_tail_review" && r.keep));
    }
    #[test]
    fn isolated_spot_wins_over_weaker_scene_chain() {
        let js = [(196.55, 2), (226.50, 2), (256.3, 1), (301.1, 1)]
            .map(|(time, strength)| Join { time, strength });
        let s = improve(&js, 360., &[(118.4, 189.7)], &[]);
        assert!(
            s.iter()
                .any(|x| !x.keep && x.start == 196.55 && x.end == 226.5)
        );
        assert!(s.iter().any(|x| !x.keep && x.start == 189.7));
        assert!(s.iter().all(|x| x.keep || x.end <= 226.5));
    }
    #[test]
    fn groups_spots_and_retains_short_id() {
        let joins = [7., 22., 52., 56., 80., 110., 125.].map(|time| Join { time, strength: 4 });
        let s = partition(&joins, 140.0);
        assert_eq!(
            s.iter().map(|s| (s.keep, s.group)).collect::<Vec<_>>(),
            [
                (true, 0),
                (false, 1),
                (false, 1),
                (false, 1),
                (true, 0),
                (false, 2),
                (false, 2),
                (true, 0)
            ]
        );
        assert_eq!(s[3].reason, "short_id_review");
        assert!(s.windows(2).all(|w| w[0].end == w[1].start));
    }

    #[test]
    fn scene_cadence_is_review_only() {
        let joins = [7., 22., 37., 52.].map(|time| Join { time, strength: 1 });
        let s = partition(&joins, 60.0);
        assert!(s.iter().all(|s| s.keep));
        assert_eq!(
            s.iter()
                .filter(|s| s.reason == "spot_cadence_review")
                .count(),
            3
        );
    }

    #[test]
    fn ffmpeg_detects_bounded_break_with_and_without_audio() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = std::env::temp_dir().join(format!("cutter-detect-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let dir = Scratch(dir);
        let av = dir.0.join("with audio.mkv");
        let video = dir.0.join("video-only.mkv");
        let black = [7, 22, 52, 56]
            .map(|t| {
                format!(
                    "drawbox=c=black:t=fill:enable='between(t,{:.2},{:.2})'",
                    t as f64 - 0.25,
                    t as f64 + 0.15
                )
            })
            .join(",");
        let quiet = [7, 22, 52, 56]
            .map(|t| format!("between(t,{:.2},{:.2})", t as f64 - 0.30, t as f64 + 0.30))
            .join("+");
        let output = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=96x72:r=10:d=62",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=8000:duration=62",
                "-vf",
                &black,
                "-af",
                &format!("volume='not({quiet})':eval=frame"),
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&av)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(&av)
            .args(["-map", "0:v:0", "-c", "copy"])
            .arg(&video)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for (path, strength) in [(&av, 4), (&video, 2)] {
            let data = measure(path, 2.0, 58.0).unwrap();
            assert_eq!(data.frames, 580);
            let joins = joins(data, 58.0);
            for t in [5., 20., 50., 54.] {
                assert!(
                    joins
                        .iter()
                        .any(|j| (j.time - t).abs() <= 0.2 && j.strength == strength),
                    "{:?}",
                    joins
                );
            }
            let result = scan(path.to_str().unwrap(), 2.0, 58.0).unwrap();
            let packet: serde_json::Value = serde_json::from_str(&result).unwrap();
            let mut rows = packet[0].as_array().unwrap().clone();
            crate::context::refine(&mut rows, &packet[1]).unwrap();
            assert_eq!(rows[0]["start"].as_f64(), Some(2.));
            let last = rows.last().unwrap();
            assert_eq!(last["end"].as_f64(), Some(60.));
            assert_eq!(last["reason"], "program");
            assert_eq!(last["group"], 0);
            assert_eq!(last["keep"], false);
            let result = serde_json::to_string(&rows).unwrap();
            assert_eq!(result.matches("\"keep\":true").count(), 3, "{result}");
            assert_eq!(
                result.matches("\"reason\":\"short_id_review\"").count(),
                1,
                "{result}"
            );
        }
        let eof = scan(video.to_str().unwrap(), 60.0, 8.0).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&eof).unwrap()[0],
            serde_json::json!([{"start":60,"end":62,"keep":false,"reason":"program","group":0}])
        );
        assert!(scan(video.to_str().unwrap(), 65.0, 2.0).is_err());
    }

    #[test]
    fn rejects_invalid_window() {
        assert!(scan("unused", f64::NAN, 5.0).is_err());
        assert!(scan("unused", 0.0, 0.0).is_err());
    }
}
