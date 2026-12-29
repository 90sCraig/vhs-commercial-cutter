use super::*;
// Read the integer presentation ticks: pts_time loses fractions on long captures.
fn pick(log: &str, t: f64) -> Option<f64> {
    let mut previous = -1.;
    let mut tick = None;
    let mut peaks = vec![];
    for line in log.lines() {
        if line.starts_with("frame:") {
            let v = line
                .split_once("pts:")?
                .1
                .split_whitespace()
                .next()?
                .parse::<i64>()
                .ok()? as f64
                / 1e6;
            if v <= previous {
                return None;
            }
            previous = v;
            tick = Some(v);
        } else if let Some(s) = line.strip_prefix("lavfi.scd.score=") {
            let v = tick.take()?;
            let score = s.parse::<f64>().ok()?;
            if (v - t).abs() <= 0.35 && score >= 8. {
                peaks.push((v, score))
            }
        }
    }
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let &(time, score) = peaks.first()?;
    if peaks
        .iter()
        .skip(1)
        .any(|&(x, s)| (x - time).abs() > 0.075 && s > score * 0.75)
    {
        return None;
    }
    peaks
        .iter()
        .filter(|&&(x, s)| (x - time).abs() < 0.055 && s >= score * 0.75)
        .map(|p| p.0)
        .min_by(f64::total_cmp)
}
fn snap(s: &Session, t: f64) -> R<Vec<u8>> {
    let _lock = s.frames.lock().map_err(err)?;
    let start = (t - 0.65).max(0.);
    let o=Command::new("ffmpeg").args(["-nostdin","-loglevel","error","-threads","2","-filter_threads","1","-copyts","-start_at_zero","-ss",&format!("{start:.6}"),"-t","1.3","-protocol_whitelist","file","-i",&s.file,"-map","0:V:0","-an","-vf","settb=AVTB,scale=96:72,crop=84:64,format=yuv420p,scdet=threshold=0,metadata=print:key=lavfi.scd.score:file=-","-frames:v","180","-f","null","-"]).output().map_err(err)?;
    if !o.status.success() || stamp(&s.file)? != s.stamp {
        return Err("Could not check this cut".into());
    }
    let time = pick(&String::from_utf8_lossy(&o.stdout), t)
        .filter(|x| *x >= 0. && *x < s.d)
        .ok_or("No unambiguous picture change within 350 ms. Use frame steps.")?;
    Ok(json!({"time":time}).to_string().into_bytes())
}
#[test]
fn snap_precision() {
    let a = "frame:0 pts:14400123123 pts_time:14400.1\nlavfi.scd.score=17.04\n";
    assert_eq!(pick(a, 14400.), Some(14400.123123));
    assert_eq!(pick(a, 14401.), None);
    assert_eq!(
        pick(
            &format!("{a}frame:1 pts:14400300000 pts_time:14400.3\nlavfi.scd.score=16.0"),
            14400.
        ),
        None
    );
}
// -start_at_zero keeps presentation times on the same clock as input -ss.
pub fn get(s: &Session, query: &str, thumb: bool) -> R<Vec<u8>> {
    let (at, dir) = query.split_once("&dir=").unwrap_or((query, ""));
    let t = at.parse::<f64>().map_err(err)?;
    if !(0.0..=s.d).contains(&t) || stamp(&s.file)? != s.stamp {
        return Err("Invalid time or changed file".into());
    }
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-threads",
        "2",
        "-filter_threads",
        "1",
    ]);
    if thumb {
        let _guard = s.thumbnails.lock().map_err(err)?;
        let out=cmd.args(["-v","error","-ss",&format!("{t:.6}"),"-i",&s.file,"-map","0:v:0","-an","-frames:v","1","-vf","scale=192:144:force_original_aspect_ratio=decrease,pad=192:144:(ow-iw)/2:(oh-ih)/2,setsar=1","-c:v","mjpeg","-q:v","5","-f","image2pipe","-"]).output().map_err(err)?;
        if out.status.success() && out.stdout.starts_with(&[255, 216]) {
            return Ok(out.stdout);
        }
        return Err("No preview frame".into());
    }
    if dir == "snap" {
        return snap(s, t);
    }
    if !matches!(dir, "-1" | "1") {
        return Err("Invalid direction".into());
    }
    let mut cache = s.frames.lock().map_err(err)?;
    let neighbor = |times: &[f64]| {
        if dir == "1" {
            times.iter().copied().find(|&v| v > t + 0.000002)
        } else {
            times.iter().copied().rev().find(|&v| v < t - 0.000002)
        }
    };
    if cache.first().is_none_or(|&v| v >= t) || cache.last().is_none_or(|&v| v <= t) {
        let start = (t - 1.5).max(0.);
        let out = cmd
            .args([
                "-v",
                "info",
                "-copyts",
                "-start_at_zero",
                "-ss",
                &format!("{start:.6}"),
                "-t",
                "3.2",
                "-i",
                &s.file,
                "-map",
                "0:v:0",
                "-an",
                "-vf",
                "settb=AVTB,showinfo=checksum=0",
                "-frames:v",
                "240",
                "-fps_mode",
                "passthrough",
                "-f",
                "null",
                "-",
            ])
            .output()
            .map_err(err)?;
        if !out.status.success() {
            return Err("Cannot read frame timestamps".into());
        }
        *cache = String::from_utf8_lossy(&out.stderr)
            .lines()
            .filter_map(|l| {
                Some(
                    l.split_once(" pts:")?
                        .1
                        .split_whitespace()
                        .next()?
                        .parse::<i64>()
                        .ok()? as f64
                        / 1e6,
                )
            })
            .filter(|v| *v >= start - 0.00001 && *v < s.d)
            .collect();
    }
    let time = neighbor(&cache)
        .filter(|v| (*v - t).abs() <= 1.5)
        .ok_or("No adjacent frame; check recording edge or time gap")?;
    Ok(json!({"time":time}).to_string().into_bytes())
}
