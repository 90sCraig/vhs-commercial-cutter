use super::*;
type Span = (f64, f64);
fn n(x: &V) -> f64 {
    x.as_f64().unwrap()
}
// Profile the current measurement window, not the station or file.
fn profile(w: &V) -> (usize, usize) {
    let mut fades = 0;
    let mut paired = 0;
    for j in w[2].as_array().unwrap() {
        match j[1].as_i64() {
            Some(4) => {
                fades += 1;
                paired += 1
            }
            Some(2) => fades += 1,
            _ => (),
        }
    }
    (fades, paired)
}
pub fn suggest(rows: &[V], windows: &[V]) -> Vec<(usize, usize)> {
    let paired: Vec<_> = windows
        .iter()
        .flat_map(|w| {
            w[2].as_array()
                .unwrap()
                .iter()
                .filter(|j| j[1] == 4)
                .map(move |j| n(&w[0]) + n(&j[0]))
        })
        .collect();
    let strong = |t: f64| paired.iter().any(|x| (x - t).abs() < 0.15);
    let mut i = 0;
    let mut proposals = vec![];
    while i < rows.len() {
        if rows[i]["keep"] != true {
            i += 1;
            continue;
        }
        let first = i;
        while i < rows.len() && rows[i]["keep"] == true {
            i += 1
        }
        let Some(j) = (first..i).find(|&j| strong(n(&rows[j]["start"]))) else {
            continue;
        };
        let t = n(&rows[j]["start"]);
        if j == first
            || i - j < 3
            || t - n(&rows[first]["start"]) < 45.
            || !rows[first..j]
                .iter()
                .all(|r| r["reason"] == "commercial_spot_cadence")
        {
            continue;
        }
        // Disregard dual cues when they saturate the local window: they do not distinguish the opening.
        if !windows.iter().any(|w| {
            let start = n(&w[0]);
            let (f, p) = profile(w);
            start <= t && t < start + n(&w[1]) && p >= 4 && p < f
        }) {
            continue;
        }
        if rows[j..j + 3].iter().all(|r| strong(n(&r["end"]))) {
            proposals.push((first, j))
        }
    }
    proposals
}
// A short closing promo may hand off to a station card before a long dropout.
pub fn tails(rows: &[V], windows: &[V]) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    for (i, pair) in rows.windows(2).enumerate() {
        let r = &pair[0];
        let next = &pair[1];
        let end = n(&r["end"]);
        if r["keep"] != true
            || next["keep"] != false
            || end - n(&r["start"]) > 15.5
            || next["reason"] != "program"
        {
            continue;
        }
        let t = windows
            .iter()
            .flat_map(|w| {
                w[3].as_array()
                    .unwrap()
                    .iter()
                    .map(move |b| (n(&w[0]) + n(&b[0]), n(&b[1]) - n(&b[0])))
            })
            .filter(|&(t, _)| t > end + 1.)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((t, len)) = t
            && len >= 2.5
            && t > end + 3.
            && t <= end + 20.
            && t + 1. < n(&next["end"])
        {
            out.push((i, t))
        }
    }
    out
}
fn spans(rows: &[V]) -> Vec<Span> {
    rows.iter()
        .filter(|r| r["keep"] == true)
        .map(|r| (n(&r["start"]), n(&r["end"])))
        .collect()
}
fn score(x: &V, input: Vec<Span>) -> [f64; 8] {
    let mut runs: Vec<Span> = vec![];
    for (a, b) in input {
        if let Some(last) = runs.last_mut()
            && a <= last.1 + 0.001
        {
            last.1 = b
        } else {
            runs.push((a, b))
        }
    }
    let mut s = [0.; 8];
    let refs = x["refs"].as_array().unwrap();
    let kept = |a: f64, b: f64| {
        runs.iter()
            .map(|&(u, v)| (v.min(b) - u.max(a)).max(0.))
            .sum::<f64>()
    };
    for (i, r) in refs.iter().enumerate() {
        let (a, b) = (n(&r[0]), n(&r[1]));
        let l = (a - 30.).max(if i == 0 {
            0.
        } else {
            (a + n(&refs[i - 1][1])) / 2.
        });
        let h = (b + 30.).min(if i + 1 == refs.len() {
            n(&x["duration"])
        } else {
            (b + n(&refs[i + 1][0])) / 2.
        });
        let inside: Vec<_> = runs.iter().filter(|&&(u, v)| v > a && u < b).collect();
        s[0] += b - a;
        s[1] += kept(a, b);
        s[2] += kept(l, a) + kept(b, h);
        if inside.is_empty() {
            s[3] += 1.
        } else if inside.len() == 1
            && (inside[0].0 - a).abs() <= 3.
            && (inside[0].1 - b).abs() <= 3.
        {
            s[4] += 1.
        }
        s[5] += inside.len().saturating_sub(1) as f64;
    }
    s[6] = kept(0., n(&x["duration"]));
    s[7] = runs.len() as f64;
    s
}
pub fn run() -> R<()> {
    let now = std::time::Instant::now();
    let path = std::env::args_os().nth(2).ok_or("Usage: cutter-lab --benchmark FIXTURE.json")?;
    let set: Vec<V> = serde_json::from_slice(&std::fs::read(path).map_err(err)?).map_err(err)?;
    assert_eq!(set.len(), 6);
    let mut totals = [[0.; 8]; 5];
    let mut report = String::from(
        "Cutter Lab | historical through Alpha 9 only (no Alpha 10 picture pass) | 6 complete scans, 18 marked intervals\nNo video decoded. Deltas compare automatic selections. All reviews simulates accepting all optional changes.\n",
    );
    for (i, x) in set.iter().enumerate() {
        let mut rows = x["rows"].as_array().unwrap().clone();
        let w = x["joins"].as_array().unwrap();
        let mut sets: Vec<Vec<Span>> = ["comskip", "tv", "alpha5"]
            .iter()
            .map(|k| serde_json::from_value(x[*k].clone()).unwrap())
            .collect();
        assert_eq!(sets[2], spans(&rows));
        let mut automatic = rows.clone();
        auto::plan(&mut automatic, w);
        sets.push(spans(&automatic));
        let extensions = rescue::detect(&rows, w);
        let changes = suggest(&rows, w);
        for &(a, b) in &changes {
            report += &format!(
                "{}: review start {:.2} -> {:.2} s\n",
                i + 1,
                n(&rows[a]["start"]),
                n(&rows[b]["start"])
            );
            for r in &mut rows[a..b] {
                r["keep"] = json!(false)
            }
        }
        for (idx, t) in tails(&rows, w) {
            report += &format!(
                "{}: review end {:.2} -> {:.2} s\n",
                i + 1,
                n(&rows[idx]["end"]),
                t
            );
            rows[idx]["end"] = json!(t);
        }
        for hint in extensions {
            report += &format!(
                "{}: {} | earlier {:.2}, return {:?}\n",
                i + 1,
                hint.cue,
                hint.from,
                hint.to
            );
            rows[hint.first]["start"] = json!(hint.from);
            if let Some(t) = hint.to {
                rows[hint.last]["end"] = json!(t)
            }
        }
        sets.push(spans(&rows));
        let mut old = [0.; 8];
        for (j, set) in sets.into_iter().enumerate() {
            let s = score(x, set);
            if j == 2 {
                old = s
            }
            if j == 3 {
                report += &format!(
                    "Tape {} | kept delta {:+.2}s | adjacent delta {:+.2}s | missed breaks {:.0} | gaps {:.0}\n",
                    i + 1,
                    s[1] - old[1],
                    s[2] - old[2],
                    s[3],
                    s[5]
                )
            }
            for (a, b) in totals[j].iter_mut().zip(s) {
                *a += b
            }
        }
    }
    report += "\nMethod          Kept    Nearby s   Misses   Clean   Gaps   Selected s\n";
    for (name, s) in [
        "Comskip",
        "tv-ad-detect",
        "Alpha 8 auto",
        "Alpha 9 auto",
        "All reviews",
    ]
    .iter()
    .zip(totals)
    {
        report += &format!(
            "{name:<14} {:5.2}% {:10.2} {:8.0} {:7.0} {:6.0} {:12.2}\n",
            100. * s[1] / s[0],
            s[2],
            s[3],
            s[4],
            s[5],
            s[6]
        )
    }
    println!(
        "{report}Kept = marked duration retained. Nearby = selected within 30s outside marks,\nnot confirmed program. Clean = both ends within 3s. Not full-tape accuracy.\nReplay: {} ms",
        now.elapsed().as_millis()
    );
    Ok(())
}
pub fn receipt(s: &Session, rows: &[V], w: &[V], reused: usize, wall: f64) -> R<()> {
    let windows: Vec<_> = w
        .iter()
        .map(|v| {
            let (f, p) = profile(v);
            json!({"from_s":v[0],"length_s":v[1],"fades":f,"paired":p})
        })
        .collect();
    let mode = if env::var_os("CUTTER_NVDEC").is_some() {
        "cuda_requested"
    } else {
        "cpu"
    };
    let r = json!({"version":14,"mode":mode,"source_id":format!("{:016x}",s.stamp),"duration_s":s.d,"wall_s":wall,"cached_windows":reused,"windows":windows,"segments":rows});
    save(&s.dir.join(format!("analysis-{mode}.json")), &r)?;
    println!(
        "{mode}: {} windows, {reused} cached, {wall:.2}s elapsed",
        w.len()
    );
    Ok(())
}
pub fn batch(paths: &[String]) -> R<()> {
    let mut files = vec![];
    let mut unique = std::collections::HashSet::new();
    for p in paths {
        let f = fs::canonicalize(p).map_err(err)?;
        if !f.is_file() || !unique.insert(f.clone()) {
            return Err("Use distinct capture files".into());
        }
        files.push(f)
    }
    if files.len() < 5 {
        return Err("Choose at least five complete, distinct original captures".into());
    }
    for (i, f) in files.iter().enumerate() {
        println!("Capture {} / {}", i + 1, files.len());
        let status = Command::new(env::current_exe().map_err(err)?)
            .arg(f)
            .arg("--scan")
            .status()
            .map_err(err)?;
        if !status.success() {
            return Err("Incomplete batch. Rerun selection to reuse completed windows.".into());
        }
    }
    println!("Analysis complete. Review references required for accuracy scoring.");
    Ok(())
}
