//! Advisory only. A visual vote cannot read the ad decisions, source ID or edit.
use serde_json::{Value as V, json};
type Pic = [u64; 10];
const STEP: f64 = 5.;
fn distance(a: &Pic, b: &Pic) -> u32 {
    [8, 9]
        .iter()
        .map(|&i| {
            let x = a[i] ^ b[i];
            ((x | (x >> 1)) & 0x5555555555555555).count_ones()
        })
        .sum()
}
fn flat(p: &Pic) -> bool {
    let edges: u32 = p[..4].iter().map(|x| x.count_ones()).sum();
    edges <= 3
        && [0, 1, 2, 3].iter().any(|n| {
            let c = *n * 0x5555555555555555;
            distance(p, &[0, 0, 0, 0, 0, 0, 0, 0, c, c]) <= 2
        })
}
#[derive(Clone, Default)]
struct Block {
    pics: Vec<Pic>,
    mask: [u64; 4],
    motion: bool,
    blank: bool,
    dark: bool,
}
fn block(p: &[Pic]) -> Block {
    let mut b = Block::default();
    if p.is_empty() {
        return b;
    }
    b.blank = p.len() >= 6 && p.iter().filter(|x| flat(x)).count() * 10 >= 9 * p.len();
    b.dark = b.blank && p.iter().all(|x| x[4..8].iter().all(|v| *v >= 12));
    if b.blank {
        return b;
    }
    b.motion = p.windows(2).filter(|s| distance(&s[0], &s[1]) >= 3).count() >= 2;
    for k in 0..4 {
        for j in 0..64 {
            let m = 1u64 << j;
            if p.iter().filter(|v| v[k] & m != 0).count() * 5 >= 4 * p.len() {
                b.mask[k] |= m
            }
        }
    }
    b.pics = p.iter().filter(|x| !flat(x)).step_by(3).copied().collect();
    b
}
// Match multiple representative pictures, not just a dark frame or a single scene cut.
fn similar(a: &Block, b: &Block) -> bool {
    a.pics
        .iter()
        .filter(|p| {
            b.pics
                .iter()
                .any(|q| distance(p, q) <= 15 && (4..8).all(|k| p[k].abs_diff(q[k]) <= 3))
        })
        .count()
        >= 2
}
fn vote(bs: &[Block], i: usize) -> (usize, usize, &'static str) {
    let a = &bs[i];
    if a.blank {
        return (0, 0, if a.dark { "dark" } else { "flat" });
    }
    if a.pics.len() < 2 {
        return (0, 0, "unknown");
    }
    let (mut left, mut right, mut far, mut corner) = (0, 0, 0, 0);
    for j in i.saturating_sub(18)..(i + 19).min(bs.len()) {
        let b = &bs[j];
        if i == j || b.blank || !b.motion {
            continue;
        }
        if similar(a, b) {
            if j < i {
                left += 1
            } else {
                right += 1
            }
            if i.abs_diff(j) >= 5 {
                far += 1
            }
        }
        if i.abs_diff(j) >= 3
            && (0..4).any(|k| {
                (a.mask[k] & b.mask[k]).count_ones() >= 5
                    && (a.mask[k] & b.mask[k]).count_ones() * 2
                        >= (a.mask[k] | b.mask[k]).count_ones()
            })
        {
            corner += 1
        }
    }
    let mut bits = 0;
    let mut score = 0;
    if left > 0 && right > 0 {
        bits |= 1;
        score += 32
    }
    if far >= 2 {
        bits |= 2;
        score += 30
    }
    if corner >= 3 {
        bits |= 4;
        score += 40
    }
    if left + right >= 5 {
        bits |= 8;
        score += 18
    }
    if a.motion && bits != 0 {
        score += 10;
        bits |= 16
    }
    (score.min(100), bits, "ok")
}
// Build scenes independently of visual vote scores, break labels and edit state.
// A cut between camera angles is not a segment boundary.
fn linked(a: &Block, b: &Block) -> bool {
    !a.blank
        && !b.blank
        && (a.motion || b.motion)
        && (similar(a, b)
            || (0..4).any(|k| {
                let shared = (a.mask[k] & b.mask[k]).count_ones();
                shared >= 6 && shared * 2 >= (a.mask[k] | b.mask[k]).count_ones()
            }))
}
fn cross(a: &[Block], b: &[Block]) -> usize {
    let mut seen = vec![false; b.len()];
    let mut count = 0;
    for x in a {
        if let Some((j, _)) = b
            .iter()
            .enumerate()
            .find(|(j, y)| !seen[*j] && linked(x, y))
        {
            seen[j] = true;
            count += 1;
        }
    }
    count
}
fn structure(bs: &[Block], ws: &[V]) -> Vec<(usize, usize, u8)> {
    structure_pass(bs, ws, false)
}
fn structure_pass(bs: &[Block], ws: &[V], relaxed: bool) -> Vec<(usize, usize, u8)> {
    let n = bs.len();
    let mut edge = vec![0u8; n + 1];
    let mut cuts = vec![0usize; n + 1];
    let mut covered = 0.;
    for w in ws {
        let offset = w[0].as_f64().unwrap();
        for j in w[2].as_array().unwrap() {
            let t = (offset + j[0].as_f64().unwrap()) / STEP;
            let i = t.round() as usize;
            if i <= n {
                let strength = j[1].as_u64().unwrap();
                if strength >= 2 && !(relaxed && strength == 3) {
                    edge[i] = edge[i].max(strength as u8)
                }
            }
        }
        for s in w[4].as_array().unwrap() {
            let t = (offset + s[0].as_f64().unwrap()) / STEP;
            let i = t as usize;
            if t * STEP >= covered && i < n && s[1].as_f64().unwrap() >= 12. {
                cuts[i] += 1
            }
        }
        covered = offset + w[1].as_f64().unwrap();
    }
    let mut stop = vec![false; n + 1];
    stop[0] = true;
    stop[n] = true;
    for i in 0..n {
        if bs[i].blank || bs[i].pics.is_empty() {
            stop[i] = true;
            stop[i + 1] = true;
            continue;
        }
        if i == 0 {
            continue;
        }
        let l = &bs[i.saturating_sub(9)..i];
        let r = &bs[i..n.min(i + 9)];
        // Paired fades, dense transition clusters, or a production change with no returning shots.
        let cluster = edge[i.saturating_sub(12)..n.min(i + 12) + 1]
            .iter()
            .filter(|x| **x >= 2)
            .count()
            >= 3;
        if edge[i] == 4 || (edge[i] >= 2 && (cluster || cross(l, r) < 2)) {
            stop[i] = true;
            continue;
        }
        if l.len() == 9 && r.len() == 9 && cross(l, r) == 0 {
            let a: usize = cuts[i - 9..i].iter().sum();
            let b: usize = cuts[i..i + 9].iter().sum();
            if a.max(b) >= 14 && a.min(b) * 3 < a.max(b) && cuts[i] + cuts[i - 1] > 0 {
                stop[i] = true
            }
        }
    }
    let mut spans = Vec::new();
    let mut start = 0;
    for end in 1..=n {
        if !stop[end] {
            continue;
        }
        let s = &bs[start..end];
        let len = s.len();
        let mut why = 0u8;
        if len >= 9 && s.iter().filter(|x| x.motion).count() * 5 >= len {
            let mut anchors = 0;
            for i in 0..len {
                if (i + 5..len.min(i + 37)).any(|j| linked(&s[i], &s[j])) {
                    anchors += 1
                }
            }
            if anchors >= 2 && anchors * 12 >= len {
                why |= 1
            }
            let density = cuts[start..end].iter().sum::<usize>();
            if len >= 24 && density <= len * 2 && s.iter().filter(|b| b.motion).count() * 3 >= len {
                why |= 2
            }
        }
        spans.push((start, end, why));
        start = end;
    }
    // Confirm visual returns across an interruption, never assign the intervening material.
    for i in 0..spans.len() {
        let (a, b, _) = spans[i];
        if b - a < 9 {
            continue;
        }
        for j in i + 1..spans.len() {
            let (c, d, _) = spans[j];
            if c - b > 72 {
                break;
            }
            if d - c < 9 || c - b < 2 || (spans[i].2 == 0 && spans[j].2 == 0) {
                continue;
            }
            if cross(&bs[a.max(b.saturating_sub(24))..b], &bs[c..d.min(c + 24)]) >= 4 {
                spans[i].2 |= 4;
                spans[j].2 |= 4;
                break;
            }
        }
    }
    let mut out = vec![(0, 0, 0); n];
    for (a, b, why) in spans {
        if why != 0 {
            out[a..b].fill((a, b, why))
        }
    }
    out
}
#[test]
fn interruption_survives() {
    let mut b = Block::default();
    b.motion = true;
    b.pics = vec![[3; 10]; 3];
    let mut bs = vec![b; 55];
    for x in &mut bs[25..30] {
        x.blank = true
    }
    let s = structure(&bs, &[]);
    assert_eq!(s[0].1, 25);
    assert_eq!(s[26].2, 0);
    assert_eq!(s[30].0, 30);
    assert_ne!(s[30].2 & 4, 0);
    assert_eq!(structure(&bs[..6], &[])[0].2, 0)
}
fn blocks(windows: &[V], duration: f64) -> Vec<Block> {
    let mut frames = Vec::new();
    for w in windows {
        let from = (w[0].as_f64().unwrap_or(0.) * 2.).round() as usize;
        if let Some(p) = w[5].as_array() {
            for row in p.iter().skip(frames.len().saturating_sub(from)) {
                let mut a = [0; 10];
                for k in 0..10 {
                    a[k] = row[k].as_u64().unwrap_or(0)
                }
                frames.push(a)
            }
        }
    }
    let mut bs: Vec<_> = frames.chunks(10).map(block).collect();
    bs.resize((duration / STEP).ceil() as usize, Block::default());
    bs
}
fn classify(program: bool, ad: bool) -> &'static str {
    match (program, ad) {
        (true, true) => "conflict",
        (true, false) => "program",
        (false, true) => "break",
        _ => "unknown",
    }
}
// Only join gaps bracketed by independent program evidence. A relaxed scene
// model supplies positive continuity; it cannot override a selection or a fade.
fn reconcile(out: &mut [V], bs: &[Block], windows: &[V]) {
    let relaxed = structure_pass(bs, windows, true);
    let mut fades = vec![];
    let mut cues = vec![];
    for w in windows {
        let offset = w[0].as_f64().unwrap();
        for j in w[2].as_array().unwrap() {
            let t = offset + j[0].as_f64().unwrap();
            match j[1].as_u64().unwrap() {
                2 | 4 => fades.push(t),
                3 => cues.push(t),
                _ => {}
            }
        }
    }
    let mut i = 0;
    while i < out.len() {
        if out[i][4] != "unknown" {
            i += 1;
            continue;
        }
        let start = i;
        while i < out.len() && out[i][4] == "unknown" {
            i += 1
        }
        if start == 0 || i == out.len() || out[start - 1][4] != "program" || out[i][4] != "program"
        {
            continue;
        }
        let l = out[start][0].as_f64().unwrap();
        let r = out[i][0].as_f64().unwrap();
        if r - l > 180.
            || l - out[start - 1][8].as_f64().unwrap() < 30.
            || out[i][9].as_f64().unwrap() - r < 30.
            || out[start..i].iter().any(|x| x[5] != "ok")
            || fades.iter().any(|t| *t >= l - 2.5 && *t <= r + 2.5)
        {
            continue;
        }
        let a = (l / STEP) as usize;
        let b = (r / STEP) as usize;
        if a == 0 || b >= bs.len() {
            continue;
        }
        let (x, y, mask) = relaxed[a];
        if mask & 3 == 0 || x >= a || y <= b {
            continue;
        }
        let local: Vec<_> = cues
            .iter()
            .filter(|t| **t >= l - 2.5 && **t <= r + 2.5)
            .copied()
            .collect();
        if local.is_empty()
            || local.iter().any(|p| {
                local
                    .iter()
                    .any(|q| [15., 30., 60.].iter().any(|d| (q - p - d).abs() < 0.45))
            })
        {
            continue;
        }
        let left = &bs[a.saturating_sub(15)..a];
        let right = &bs[b..(b + 15).min(bs.len())];
        let mid = &bs[a..b];
        let related = cross(left, mid) + cross(mid, right);
        if related == 0 && cross(left, right) < 2 {
            continue;
        }
        if b - a >= 12 && (cross(left, mid) == 0 || cross(mid, right) == 0) {
            continue;
        }
        for row in &mut out[start..i] {
            row[4] = json!("program");
            row[10] = json!(8);
        }
    }
    let mut pos = 0;
    while pos < out.len() {
        if out[pos][4] != "program" {
            pos += 1;
            continue;
        }
        let a = pos;
        while pos < out.len() && out[pos][4] == "program" {
            pos += 1
        }
        let l = out[a][0].clone();
        let r = out[pos - 1][1].clone();
        for row in &mut out[a..pos] {
            row[8] = l.clone();
            row[9] = r.clone()
        }
    }
}
#[test]
fn protected_material() {
    let bs = vec![Block::default(); 40];
    for name in ["break", "unknown", "conflict"] {
        let mut rows = vec![
            json!([0., 60., 0, false, "program", "ok", 0, "", 0., 60., 1]),
            json!([
                60.,
                70.,
                0,
                name != "unknown",
                name,
                "flat",
                0,
                "",
                0.,
                0.,
                0
            ]),
            json!([70., 170., 0, false, "program", "ok", 0, "", 70., 170., 1]),
        ];
        let old = rows.clone();
        reconcile(&mut rows, &bs, &[]);
        assert_eq!(rows, old)
    }
}
pub fn compare(windows: &[V], rows: &[V], duration: f64) -> V {
    let bs = blocks(windows, duration);
    let spans = structure(&bs, windows);
    let vs: Vec<_> = (0..bs.len()).map(|i| vote(&bs, i)).collect();
    let mut out = vec![];
    for r in rows {
        let mut t = r["start"].as_f64().unwrap();
        let end = r["end"].as_f64().unwrap();
        let ad = r["keep"] == true;
        while t < end {
            let i = (t / STEP).floor() as usize;
            let stop = end.min((i + 1) as f64 * STEP);
            let (score, bits, signal) = vs.get(i).copied().unwrap_or((0, 0, "unknown"));
            let (a, b, why) = spans.get(i).copied().unwrap_or_default();
            out.push(json!([
                t,
                stop,
                score,
                ad,
                classify(why != 0, ad),
                signal,
                bits,
                if ad {
                    r["reason"].as_str().unwrap_or("selected")
                } else {
                    ""
                },
                a as f64 * STEP,
                (b as f64 * STEP).min(duration),
                why
            ]));
            t = stop;
        }
    }
    reconcile(&mut out, &bs, windows);
    json!({"schema":3,"columns":["start","end","visual_strength","break_selected","class","picture","evidence_mask","break_reason","block_start","block_end","structure_mask"],"threshold":60,"rows":out})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neither_is_not_program() {
        assert_eq!(classify(false, false), "unknown");
        assert_eq!(classify(true, true), "conflict");
        assert_eq!(classify(true, false), "program");
        assert_eq!(classify(false, true), "break")
    }
    #[test]
    fn preserve_edges_and_flat() {
        let w = json!([0., 5., [], [], [], vec![[0u64; 10]; 10]]);
        let a = json!({"start":0.,"end":2.75,"keep":true});
        let b = json!({"start":2.75,"end":5.,"keep":false});
        let v = compare(&[w], &[a, b], 5.);
        assert_eq!(v["rows"][0][1], 2.75);
        assert_eq!(v["rows"][1][5], "flat");
        assert_eq!(v["rows"][1][4], "unknown");
    }
    #[test]
    fn recurring_pictures() {
        let mut p = [[0u64; 10]; 10];
        for (i, f) in p.iter_mut().enumerate() {
            f[8] = if i % 2 == 0 { 0x123456789 } else { 0x123456abc };
            f[0] = 63
        }
        let b = vec![block(&p); 17];
        assert!(vote(&b, 8).0 >= 60);
        assert_eq!(vote(&b[..1], 0).0, 0)
    }
}
