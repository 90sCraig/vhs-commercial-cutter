//! Decide only at EOF: match both sides of repeated bumpers, not individual shots.
use super::*;
mod discovery;
mod envelope;
// A uniform luma field can have 64 bits set. Measure departure from the
// dominant two-bit shade, and motion between non-flat pictures only.
fn informative(r: &Frame) -> bool {
    let mask = u128::MAX / 3;
    let lo = r.tile & mask;
    let hi = (r.tile >> 1) & mask;
    [lo & hi, lo & !hi, !lo & hi, mask & !(lo | hi)]
        .iter()
        .all(|v| v.count_ones() <= 58)
}
fn changing(rows: &[Frame]) -> bool {
    rows.windows(2)
        .filter(|w| {
            informative(&w[0]) && informative(&w[1]) && (w[0].tile ^ w[1].tile).count_ones() >= 8
        })
        .take(3)
        .count()
        == 3
}
fn active(f: &[Frame], a: f64, b: f64) -> bool {
    let Some(rows) = f.get(tick(a)..tick(b)) else {
        return false;
    };
    let mut chunks = rows.chunks_exact(30);
    let n = chunks.len();
    n > 0 && chunks.by_ref().filter(|w| changing(w)).count() * 3 >= 2 * n
}
fn tick(t: f64) -> usize {
    (t * 2.).round_ties_even() as usize
}
fn start(x: &V) -> f64 {
    x["start"].as_f64().unwrap()
}
fn end(x: &V) -> f64 {
    x["end"].as_f64().unwrap()
}
fn keep(x: &V) -> bool {
    x["keep"] == true
}
#[derive(Clone, Copy, Default)]
struct Frame {
    tile: u128,
    dark: u32,
    edges: u32,
    diff: u32,
}
fn dark(f: &[Frame], a: f64, b: f64) -> u32 {
    let mut v: Vec<_> = f
        .get(tick(a)..tick(b))
        .unwrap_or_default()
        .iter()
        .map(|x| x.dark)
        .collect();
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    (v[v.len() / 2] + v[(v.len() - 1) / 2]) / 2
}
fn trim(m: &mut [V], f: &[Frame], p: &[u8]) {
    let cue = |t: f64| {
        let x = (10. * t).round_ties_even() as usize;
        p.get(x.saturating_sub(3)..x + 4)
            .unwrap_or_default()
            .iter()
            .copied()
            .max()
            .unwrap_or_default()
    };
    let mut drop = vec![""; m.len()];
    for i in 1..m.len().saturating_sub(1) {
        let (l, r, h) = (&m[i - 1], &m[i], &m[i + 1]);
        if !keep(r) {
            continue;
        }
        let (a, b) = (start(r), end(r));
        if !keep(l)
            && keep(h)
            && r["reason"] == "short_id_review"
            && end(l) - start(l) > 60.
            && cue(a) == 2
            && cue(b) == 2
            && dark(f, a - 3., a) >= 32
            && dark(f, a, b) >= 32
            && dark(f, b + 1., b + 5.) < 24
        {
            drop[i] = "credit_review";
        }
        if keep(l)
            && !keep(h)
            && b - a > 15.8
            && b - a < 26.
            && cue(a) == 4
            && cue(b) == 2
            && end(h) - b >= 60.
        {
            drop[i] = "return_review";
        }
        if !keep(l) || !keep(h) || cue(a) != 3 || cue(b) != 3 || cue(end(h)) != 2 {
            continue;
        }
        let mut j = i + 2;
        while j < m.len() && keep(&m[j]) && cue(end(&m[j])) == 1 {
            j += 1
        }
        if j + 1 < m.len()
            && j - i >= 4
            && keep(&m[j])
            && keep(&m[j + 1])
            && cue(end(&m[j])) == 2
            && end(&m[j]) - end(h) >= 30.
            && cue(end(&m[j + 1])) >= 2
        {
            drop[i..=j].fill("bridge_review");
        }
    }
    for (r, reason) in m.iter_mut().zip(drop) {
        if !reason.is_empty() {
            r["keep"] = json!(false);
            r["reason"] = json!(reason)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn competing_bookends_abstain() {
        let mut frames = vec![Frame::default(); 1100];
        for x in [100, 500, 540] {
            frames[x].diff = 32;
            frames[x + 6].dark = 28;
        }
        for y in [250, 690] {
            frames[y].diff = 30;
            for r in &mut frames[y - 4..y] {
                r.dark = 22;
            }
        }
        for i in [499, 539, 693] {
            frames[i].tile = u128::MAX;
        }
        let mut runs = [(70., 120.), (300., 340.)];
        recover(&frames, &mut runs);
        assert_eq!(runs, [(70., 120.), (300., 340.)]);
        frames[540].diff = 0;
        recover(&frames, &mut runs);
        assert_eq!(runs, [(50., 125.), (250., 345.)]);
    }
    #[test]
    fn protect_feedback() {
        for key in ["teach", "confirmed"] {
            let mut rows = vec![json!({"start":0.,"end":5.,"keep":true})];
            rows[0][key] = json!(true);
            let original = rows.clone();
            refine(&mut rows, &[V::Null], 5.);
            assert_eq!(rows, original);
        }
    }
}
fn recover(f: &[Frame], s: &mut [(f64, f64)]) {
    let mut options = vec![];
    for (i, &(a, b)) in s.iter().enumerate() {
        let left = tick((a - 120.).max(if i == 0 { 0. } else { s[i - 1].1 })).max(20);
        let right = tick((b + 16.).min(s.get(i + 1).map_or(b + 16., |x| x.0)))
            .min(f.len().saturating_sub(20));
        for y in tick(b) + 4..right {
            if f[y].dark > 6
                || f[y - 4..y].iter().any(|r| r.dark < 12)
                || f[y].diff + f[y + 1].diff < 25
            {
                continue;
            }
            for x in left..tick(a).saturating_sub(5) {
                if (90..=600).contains(&(y - x))
                    && f[x].diff >= 24
                    && f[x - 4..x].iter().all(|r| r.diff < 14)
                    && f[x + 1..x + 5].iter().all(|r| r.diff < 14)
                    && f[x..x + 4].iter().all(|r| r.dark < 8)
                    && f[x + 5..x + 12].iter().any(|r| r.dark >= 18)
                {
                    options.push((x, y, i))
                }
            }
        }
    }
    let dist = |i: usize, j: usize| (f[i].tile ^ f[j].tile).count_ones();
    let mut pairs = Vec::new();
    let mut bounds = vec![None; s.len()];
    let mut ambiguous = vec![false; s.len()];
    for (n, &(x, y, i)) in options.iter().enumerate() {
        for &(z, w, j) in &options[n + 1..] {
            if i == j
                || z <= y
                || (y - x).abs_diff(w - z) > 60
                || dist(x - 1, z - 1) < 18
                || dist(y + 3, w + 3) < 18
            {
                continue;
            }
            if (0..10).map(|k| dist(x + k, z + k)).sum::<u32>() <= 120
                && (1..6).map(|k| dist(y - k, w - k)).sum::<u32>() <= 60
            {
                for (index, proposal) in [(i, (x, y)), (j, (z, w))] {
                    if bounds[index].is_some_and(|old| old != proposal) {
                        ambiguous[index] = true;
                    }
                    bounds[index] = Some(proposal);
                }
                pairs.push((i, j));
            }
        }
    }
    for (i, j) in pairs {
        if ambiguous[i] || ambiguous[j] {
            continue;
        }
        for index in [i, j] {
            if let Some((a, b)) = bounds[index] {
                s[index] = (a as f64 / 2., b as f64 / 2.);
            }
        }
    }
    for i in 0..s.len() {
        let (a, b) = s[i];
        if b - a < 40. {
            continue;
        }
        let l = if i == 0 { 0. } else { s[i - 1].1 };
        let u = s.get(i + 1).map_or(f.len() as f64 / 2., |x| x.0);
        let t = tick(a - 30.);
        for j in t.saturating_sub(1)..t + 3 {
            if j as f64 / 2. > l + 15.
                && j + 5 < f.len()
                && f[j].diff > 40
                && f[j - 5..j].iter().all(|r| r.diff < 12 && r.edges > 50)
                && f[j + 1..j + 5].iter().all(|r| r.edges < 25)
            {
                s[i].0 = j as f64 / 2.;
                break;
            }
        }
        'tail: for sec in [10., 30.] {
            let t = tick(b + sec);
            for j in t - 1..t + 3 {
                if j as f64 / 2. >= u - 12. || j + 5 >= f.len() || f[j].diff <= 40 {
                    continue;
                }
                let flash = f[j - 4..j].iter().all(|r| r.diff < 12)
                    && f[j + 1].diff > 40
                    && f[j + 2..j + 5].iter().all(|r| r.diff < 15);
                let fade = f[j - 3..j].iter().all(|r| r.edges == 0)
                    && f[j - 4..j].iter().any(|r| r.diff > 45)
                    && f[j + 1..j + 4].iter().all(|r| r.diff < 15);
                if flash || fade {
                    s[i].1 = j as f64 / 2.;
                    break 'tail;
                }
            }
        }
    }
}
// Assess physical runs after recovery. Adjacent timing groups do not
// corroborate each other, but a pair embedded in a larger pod is preserved.
fn review_pairs(m: &mut [V], f: &[Frame]) {
    let mut i = 0;
    while i < m.len() {
        if !keep(&m[i]) {
            i += 1;
            continue;
        }
        let a = i;
        i += 1;
        while i < m.len() && keep(&m[i]) && (start(&m[i]) - end(&m[i - 1])).abs() < 0.001 {
            i += 1;
        }
        let run = &mut m[a..i];
        if !run
            .iter()
            .all(|r| r["reason"] == "paired_spots" && r["confirmed"] != true && r["teach"] != true)
        {
            continue;
        }
        let lo = tick(start(&run[0])).saturating_sub(2).max(1);
        let hi = (tick(end(run.last().unwrap())) + 3).min(f.len());
        let mut prev = None;
        let separated = (lo..hi)
            .filter(|&j| f[j].tile == 0 && f[j - 1].tile != 0)
            .any(|j| j - *prev.get_or_insert(j) >= 20);
        if !separated {
            for r in run {
                r["keep"] = json!(false);
                r["reason"] = json!("paired_spots_review");
            }
        }
    }
}
#[test]
fn pair_evidence() {
    let mut f = vec![Frame::default(); 160];
    for r in &mut f {
        r.tile = 9999;
    }
    let pair = vec![
        json!({"start":2.,"end":32.,"keep":true,"reason":"paired_spots","group":1}),
        json!({"start":32.,"end":62.,"keep":true,"reason":"paired_spots","group":2}),
    ];
    let mut m = pair.clone();
    review_pairs(&mut m, &f);
    assert!(
        m.iter()
            .all(|r| !keep(r) && r["reason"] == "paired_spots_review")
    );
    for field in ["confirmed", "teach"] {
        let mut m = pair.clone();
        m[1][field] = json!(true);
        review_pairs(&mut m, &f);
        assert!(m.iter().all(keep));
    }
    let mut m = pair.clone();
    m[0]["reason"] = json!("visual_recovery");
    review_pairs(&mut m, &f);
    assert!(m.iter().all(keep));
    f[4].tile = 0;
    f[65].tile = 0;
    let mut m = pair;
    review_pairs(&mut m, &f);
    assert!(m.iter().all(keep));
}
pub fn refine(m: &mut Vec<V>, cues: &[V], duration: f64) {
    if m.iter()
        .any(|r| r["confirmed"] == true || r["teach"] == true)
    {
        return;
    }
    let mut f = Vec::new();
    let mut p = vec![0u8; (duration * 10.) as usize + 10];
    for (i, w) in cues.iter().enumerate() {
        let o = w[0].as_f64().unwrap();
        let stop = cues
            .get(i + 1)
            .map_or(duration, |v| v[0].as_f64().unwrap() + 75.);
        let first = f.len() as f64 / 2.;
        for pair in w[2].as_array().unwrap() {
            let t = o + pair[0].as_f64().unwrap();
            if t >= first && t < stop {
                p[(t * 10.).round_ties_even() as usize] = pair[1].as_u64().unwrap() as u8
            }
        }
        for row in w[5]
            .as_array()
            .unwrap()
            .iter()
            .skip(tick(first - o))
            .take(((stop - first) * 2.) as usize)
        {
            let Some(v) = row.as_array() else { return };
            if v.len() != 10 {
                return;
            }
            let tile = (v[8].as_u64().unwrap() as u128) << 64 | v[9].as_u64().unwrap() as u128;
            let diff = f.last().map_or(0, |r: &Frame| (r.tile ^ tile).count_ones());
            f.push(Frame {
                tile,
                diff,
                dark: v[4..8].iter().map(|x| x.as_u64().unwrap() as u32).sum(),
                edges: v[..4]
                    .iter()
                    .map(|x| x.as_u64().unwrap().count_ones())
                    .sum(),
            })
        }
        if (f.len() as f64 / 2. - stop).abs() > 0.6 {
            return;
        }
    }
    trim(m, &f, &p);
    let mut spans: Vec<(f64, f64)> = vec![];
    for r in m.iter().filter(|x| keep(x)) {
        if let Some(last) = spans.last_mut()
            && last.1 == start(r)
        {
            last.1 = end(r)
        } else {
            spans.push((start(r), end(r)))
        }
    }
    let old = spans.clone();
    recover(&f, &mut spans);
    if spans.windows(2).any(|w| w[0].1 >= w[1].0) {
        return;
    }
    let mut additions = discovery::run(&f, &p, &spans, m);
    additions.extend(envelope::extend(
        &f,
        spans.iter().chain(&additions).copied().collect(),
    ));
    for ((a, b), (x, y)) in old.into_iter().zip(spans) {
        if x < a {
            additions.push((x, a))
        }
        if y > b {
            additions.push((b, y))
        }
    }
    for (a, b) in additions.into_iter().rev() {
        for i in (0..m.len()).rev() {
            let r = &m[i];
            let (l, h) = (start(r), end(r));
            if keep(r) || l >= b || h <= a {
                continue;
            }
            let mut parts = vec![];
            if l < a {
                let mut left = r.clone();
                left["end"] = json!(a);
                parts.push(left)
            }
            parts.push(json!({"start":a.max(l),"end":b.min(h),"reason":"visual_recovery","keep":true,"group":0}));
            if h > b {
                let mut right = r.clone();
                right["start"] = json!(b);
                parts.push(right)
            }
            m.splice(i..=i, parts);
        }
    }
    review_pairs(m, &f);
}
