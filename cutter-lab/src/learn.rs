//! Local, opt-in matching of saved examples. Never mutate the edit or scan.
use super::*;
const HZ: usize = 20;
// 50 ms loudness bins. Log compression and zero-mean matching tolerate gain changes.
pub(super) fn envelope(s: &Session) -> R<Vec<u8>> {
    let p = s.dir.join("levels-v1.bin");
    if let Ok(v) = fs::read(&p) {
        if !v.is_empty() && v.len() == (s.d * 20.).round() as usize {
            return Ok(v);
        }
    }
    // Resume only complete 600-second chunks from this stamped source.
    let mut bins = Vec::new();
    let mut start = 0.;
    while start < s.d {
        let n = (s.d - start).min(600.);
        let chunk = s.dir.join(format!("audio20-v2-{start}.bin"));
        let size = (n * HZ as f64).round() as usize;
        if let Ok(cache) = fs::read(&chunk)
            && cache.len() == size
        {
            bins.extend(cache);
            start += n;
            continue;
        }
        let pos = bins.len();
        let o = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-ss",
                &start.to_string(),
                "-t",
                &n.to_string(),
                "-protocol_whitelist",
                "file",
                "-i",
                &s.file,
                "-map",
                "0:a:0",
                "-vn",
                "-af",
                "aresample=4000:async=1:first_pts=0",
                "-ac",
                "1",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .output()
            .map_err(err)?;
        if !o.status.success() {
            return Err("Could not index audio. A readable audio track is required.".into());
        }
        if (o.stdout.len() as f64 / 8000. - n).abs() > 0.35 {
            return Err("Audio coverage incomplete; repeat scan stopped".into());
        }
        for b in o.stdout.chunks_exact(400) {
            let power = b
                .chunks_exact(2)
                .map(|v| (i16::from_le_bytes([v[0], v[1]]) as f64).powi(2))
                .sum::<f64>()
                / 200.;
            bins.push((power.max(1.).log10() * 25.) as u8);
        }
        start += n;
        bins.resize((start * HZ as f64).round() as usize, 0);
        if stamp(&s.file)? != s.stamp {
            return Err("Source changed during indexing".into());
        }
        let tmp = chunk.with_extension("part");
        fs::write(&tmp, &bins[pos..]).map_err(err)?;
        fs::rename(tmp, chunk).map_err(err)?;
        println!("Audio {:.0}%", start * 100. / s.d);
    }
    if stamp(&s.file)? != s.stamp {
        return Err("Source changed during audio indexing".into());
    }
    let tmp = p.with_extension("part");
    fs::write(&tmp, &bins).map_err(err)?;
    fs::rename(tmp, p).map_err(err)?;
    Ok(bins)
}
fn bounds(x: &V) -> Option<(usize, usize)> {
    let a = (x["start"].as_f64()? * 20.).round() as usize;
    let b = (x["end"].as_f64()? * 20.).round() as usize;
    ((80..=1800).contains(&b.saturating_sub(a))).then_some((a, b))
}
fn center(x: &[u8]) -> Option<Vec<f64>> {
    normalized(x, 4.)
}
fn normalized(x: &[u8], floor: f64) -> Option<Vec<f64>> {
    let mean = x.iter().map(|&v| v as f64).sum::<f64>() / x.len() as f64;
    let norm = x
        .iter()
        .map(|&v| (v as f64 - mean).powi(2))
        .sum::<f64>()
        .sqrt();
    if mean < 60. || norm < floor * (x.len() as f64).sqrt() {
        return None;
    }
    Some(x.iter().map(|&v| (v as f64 - mean) / norm).collect())
}
pub(super) fn prepare(s: &Session, v: &V) -> R<()> {
    let mut audio = None;
    for x in v.as_array().unwrap().iter().filter(|x| x["teach"] == true) {
        let (a, b) = bounds(x).ok_or("Teach only 4–90 second examples.")?;
        if audio.is_none() {
            audio = Some(envelope(s)?)
        }
        if !audio.as_ref().unwrap().get(a..b).is_some_and(|v| {
            center(v).is_some()
                && center(&v[10..v.len() / 2]).is_some()
                && center(&v[v.len() / 2..v.len() - 10]).is_some()
        }) {
            return Err("Not enough sound variation to remember. Uncheck Teach to save.".into());
        }
    }
    Ok(())
}
fn hits(tape: &[u8], example: &[u8]) -> Vec<(usize, f64)> {
    // Ignore edge fades. Use a sparse screen before testing every bin. Require both halves to agree.
    let n = example.len();
    if n < 80 || tape.len() < n {
        return vec![];
    }
    let edge = 10;
    let mid = n / 2;
    let x = &example[edge..n - edge];
    let Some(z) = center(x) else { return vec![] };
    let Some(l) = center(&example[edge..mid]) else {
        return vec![];
    };
    let Some(r) = center(&example[mid..n - edge]) else {
        return vec![];
    };
    let mut result: Vec<(usize, f64)> = vec![];
    for (i, w) in tape.windows(n).enumerate() {
        let y = &w[edge..n - edge];
        let mut good = 0;
        for k in 0..20 {
            let a = k * (x.len() - 5) / 20;
            let d = x[a] as i16 - x[a + 4] as i16;
            let e = y[a] as i16 - y[a + 4] as i16;
            if (d - e).abs() < 14 {
                good += 1
            }
        }
        if good < 12 {
            continue;
        }
        let corr = |a: &[f64], b: &[u8]| {
            let mut sum = 0.;
            let mut sq = 0.;
            let mut dot = 0.;
            for (&u, &v) in a.iter().zip(b) {
                let t = v as f64;
                sum += t;
                sq += t * t;
                dot += u * t;
            }
            dot / (sq - sum * sum / a.len() as f64).max(1.).sqrt()
        };
        let score = corr(&z, y).min(1.);
        let left = corr(&l, &w[edge..mid]);
        let right = corr(&r, &w[mid..n - edge]);
        // Two airings are rarely aligned to our 50 ms bins. For longer examples,
        // corroborate moderately similar matches with a smoothed envelope in BOTH halves.
        let score = if score >= 0.83 && left >= 0.72 && right >= 0.72 {
            score
        } else {
            if n < 240 || score < 0.55 || left < 0.45 || right < 0.45 {
                continue;
            }
            let smooth = |v: &[u8]| {
                v.windows(4)
                    .map(|w| (w.iter().map(|&x| x as u16).sum::<u16>() / 4) as u8)
                    .collect::<Vec<u8>>()
            };
            let test = |a: &[u8], b: &[u8]| {
                normalized(&smooth(a), 2.).map_or(0., |z| corr(&z, &smooth(b)))
            };
            let broad = test(x, y);
            if broad < 0.9
                || test(&example[edge..mid], &w[edge..mid]) < 0.83
                || test(&example[mid..n - edge], &w[mid..n - edge]) < 0.83
            {
                continue;
            }
            broad.min(1.)
        };
        if let Some(last) = result.last_mut().filter(|p| i - p.0 < n / 2) {
            if score > last.1 {
                *last = (i, score)
            }
        } else {
            result.push((i, score))
        }
    }
    result
}
// Independently inspect plausible spots and the shoulders of breaks. No training or edit writes.
pub(super) fn discover(s: &Session) -> R<String> {
    let _guard = s
        .busy
        .try_lock()
        .map_err(|_| "Another operation is running")?;
    if stamp(&s.file)? != s.stamp {
        return Err("Source changed".into());
    }
    let rows = read(&s.dir.join("suggestions.json")).ok_or("Finish the scan first")?;
    let tape = envelope(s)?;
    let mut seeds = vec![];
    for r in rows.as_array().ok_or("Invalid suggestions")? {
        if r["keep"] != true {
            continue;
        }
        let a = (r["start"].as_f64().ok_or("Missing start")? * 20.).round() as usize;
        let b = (r["end"].as_f64().ok_or("Missing end")? * 20.).round() as usize;
        if (160..=1240).contains(&b.saturating_sub(a)) {
            seeds.push((a, b));
        }
        if a >= 240 {
            seeds.push((a - 240, a));
        }
        if b + 240 <= tape.len() {
            seeds.push((b, b + 240));
        }
    }
    seeds.sort_unstable();
    seeds.dedup();
    let mut pairs: Vec<(usize, usize, usize, f64)> = vec![];
    for &(a, b) in &seeds {
        let Some(seed) = tape.get(a..b) else { continue };
        let n = b - a;
        for (j, score) in hits(&tape, seed) {
            if a.abs_diff(j) < n + 20 || score < 0.86 {
                continue;
            }
            // Reject shared silences and deep fades: check three separate interior passages, clipped around their medians.
            let robust = |v: &[u8]| {
                let mut sorted = v.to_vec();
                sorted.sort_unstable();
                let m = sorted[v.len() / 2];
                let z: Vec<u8> = v
                    .iter()
                    .map(|&x| x.clamp(m.saturating_sub(24), m.saturating_add(24)))
                    .collect();
                normalized(&z, 2.5)
            };
            let step = (n - 20) / 3;
            let mut ok = true;
            for part in 0..3 {
                let l = 10 + part * step;
                let u = l + step;
                let (Some(x), Some(y)) = (robust(&seed[l..u]), robust(&tape[j + l..j + u])) else {
                    ok = false;
                    break;
                };
                if x.iter().zip(y).map(|(x, y)| x * y).sum::<f64>() < 0.58 {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            let (l, r) = (a.min(j), a.max(j));
            if let Some(p) = pairs
                .iter_mut()
                .find(|p| p.0.abs_diff(l) < n.min(p.2) / 2 && p.1.abs_diff(r) < n.min(p.2) / 2)
            {
                if n > p.2 || (n == p.2 && score > p.3) {
                    *p = (l, r, n, score)
                }
            } else {
                pairs.push((l, r, n, score))
            }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.2));
    let mut dedup: Vec<(usize, usize, usize, f64)> = vec![];
    for p in pairs {
        if !dedup.iter().any(|d| {
            p.0 + 10 >= d.0 && p.0 + p.2 <= d.0 + d.2 + 10 && (p.1 - p.0).abs_diff(d.1 - d.0) <= 3
        }) {
            dedup.push(p)
        }
    }
    let mut pairs = dedup;
    pairs.sort_by_key(|p| p.0);
    let list:Vec<_>=pairs.iter().map(|&(a,b,n,v)|json!({"a":a as f64/20.,"b":b as f64/20.,"length":n as f64/20.,"similarity":v})).collect();
    Ok(json!({"anchors":seeds.len(),"pairs":list}).to_string())
}
pub(super) fn find(s: &Session) -> R<String> {
    let _guard = s
        .busy
        .try_lock()
        .map_err(|_| "Another operation is running")?;
    if stamp(&s.file)? != s.stamp {
        return Err("Reopen changed source".into());
    }
    let mut out = vec![];
    let mut count = 0;
    let mut target = None;
    for e in fs::read_dir(s.dir.parent().unwrap()).map_err(err)? {
        let dir = e.map_err(err)?.path();
        let Some(V::Array(rows)) = read(&dir.join("edit.json")) else {
            continue;
        };
        let mut saved = None;
        for x in rows.iter().filter(|x| x["teach"] == true) {
            let Some((a, b)) = bounds(x) else { continue };
            if saved.is_none() {
                saved = fs::read(dir.join("levels-v1.bin")).ok()
            }
            let Some(ex) = saved.as_ref().and_then(|v| v.get(a..b)) else {
                continue;
            };
            count += 1;
            if target.is_none() {
                target = Some(envelope(s)?)
            }
            for (i, score) in hits(target.as_ref().unwrap(), ex) {
                if dir == s.dir && i.abs_diff(a) < 20 {
                    continue;
                }
                out.push(json!({"start":i as f64/20.,"end":((i+b-a) as f64/20.).min(s.d),"keep":x["keep"],"score":score}));
            }
        }
    }
    out.sort_by(|a, b| {
        a["start"]
            .as_f64()
            .unwrap()
            .total_cmp(&b["start"].as_f64().unwrap())
    });
    Ok(json!({"count":count,"hits":out}).to_string())
}
#[test]
fn silence_not_an_example() {
    assert!(hits(&[0; 800], &[0; 200]).is_empty());
}
#[test]
fn agrees_across_gain() {
    let y: Vec<u8> = (0..1000)
        .map(|i| ((i * i + 335 * i) % 79 + 80) as u8)
        .collect();
    let x: Vec<_> = y[40..280].iter().map(|v| v + 12).collect();
    assert!(hits(&y, &x).iter().any(|p| p.0 == 40));
}
