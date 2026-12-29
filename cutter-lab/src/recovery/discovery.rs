//! Find missing breaks when faded transfers never meet the normal black threshold.
use super::*;
#[derive(Clone, Copy)]
struct PathScore {
    start: usize,
    score: usize,
    count: usize,
    paired: usize,
}
fn points(f: &[Frame], p: &[u8]) -> Vec<(f64, usize)> {
    let quiet: Vec<_> = p
        .iter()
        .enumerate()
        .filter(|(_, h)| **h >= 2)
        .map(|(i, _)| i as f64 / 10.)
        .collect();
    let mut d = vec![];
    let mut i = 1;
    while i < f.len() {
        if f[i].tile != 0 {
            i += 1;
            continue;
        }
        let a = i;
        while i < f.len() && f[i].tile == 0 {
            i += 1
        }
        if i - a <= 6 && i < f.len() && f[a - 1].tile != 0 {
            d.push((a + i - 1) as f64 / 4.)
        }
    }
    let near = |xs: &[f64], t: f64| {
        xs.get(xs.partition_point(|&x| x < t - 1.6))
            .is_some_and(|x| *x <= t + 1.6)
    };
    let mut v: Vec<_> = d
        .iter()
        .map(|&t| (t, if near(&quiet, t) { 2 } else { 1 }))
        .collect();
    v.extend(quiet.into_iter().filter(|&t| !near(&d, t)).map(|t| (t, 0)));
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}
fn propose(f: &[Frame], p: &[u8], known: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let pts = points(f, p);
    let mut choices = vec![];
    for (i, &(a, h)) in pts.iter().enumerate() {
        if h == 0 {
            continue;
        }
        let mut paths = vec![(
            a,
            PathScore {
                start: i,
                score: h + 1,
                count: 1,
                paired: usize::from(h == 2),
            },
        )];
        for &(b, k) in &pts[i + 1..] {
            if b - a > 240. {
                break;
            }
            let Some(mut best) = paths
                .iter()
                .rev()
                .take_while(|(t, _)| b - t <= 31.25)
                .filter(|(t, _)| [15., 30.].iter().any(|l| (b - t - l).abs() <= 1.25))
                .map(|(_, path)| *path)
                .max_by_key(|path| path.score)
            else {
                continue;
            };
            best.count += 1;
            best.score += k + 1;
            best.paired += usize::from(k == 2);
            paths.push((b, best));
            if k == 0
                || best.count < 5
                || b - a < 90.
                || best.score < 2 * best.count
                || best.paired == 0
                || known.iter().any(|&(x, y)| x < b && y > a)
            {
                continue;
            }
            // A long dark scene can supply accidental apparent fades at regular intervals.
            if f[tick(a)..tick(b)].iter().filter(|r| r.tile == 0).count() * 5 > tick(b) - tick(a) {
                continue;
            }
            if !active(f, a, b) {
                continue;
            }
            let mut end = b;
            // A trailer after several well-separated spots may lack a fade between every pair.
            if best.paired == best.count && best.count >= 5 {
                if let Some(&(t, _)) = pts.iter().find(|&&(t, h)| {
                    h == 2
                        && (t - b - 90.).abs() <= 2.
                        && p[tick(t).saturating_mul(5).saturating_sub(16)
                            ..(tick(t) * 5 + 17).min(p.len())]
                            .contains(&4)
                }) {
                    if active(f, b, t) && !known.iter().any(|&(x, y)| x < t && y > b) {
                        end = t;
                    }
                }
            }
            choices.push((best.score - best.count, pts[best.start].0, end));
        }
    }
    choices.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.total_cmp(&a.1))
            .then(b.2.total_cmp(&a.2))
    });
    let mut out = vec![];
    for (_, a, b) in choices {
        if !out.iter().any(|&(x, y)| x < b && y > a) {
            out.push((a, b))
        }
    }
    out
}
pub(super) fn run(f: &[Frame], p: &[u8], s: &[(f64, f64)], m: &[V]) -> Vec<(f64, f64)> {
    let mut extra = propose(f, p, s);
    let strong = |t: f64| {
        let i = (t * 10.).round() as usize;
        p.get(i.saturating_sub(3)..i + 4)
            .is_some_and(|x| x.contains(&4))
    };
    for (i, r) in m.iter().enumerate() {
        if i == 0 || !keep(r) || keep(&m[i - 1]) || !strong(start(r)) {
            continue;
        }
        let b = start(r);
        for row in m[..i].iter().rev() {
            if keep(row)
                || !matches!(
                    row["reason"].as_str(),
                    Some("timing_only_review" | "spot_cadence_review")
                )
            {
                break;
            }
            let a = start(row);
            if b - a > 95. {
                break;
            }
            if b - a >= 35. && strong(a) && !extra.iter().chain(s).any(|&(x, y)| x < b && y > a) {
                extra.push((a, b));
                break;
            }
        }
    }
    let mut known = s.to_vec();
    known.extend_from_slice(&extra);
    let dark = |t: f64| {
        f.get(tick(t).saturating_sub(2)..tick(t) + 3)
            .is_some_and(|v| v.iter().any(|r| r.tile == 0))
    };
    let quiet: Vec<_> = p
        .iter()
        .enumerate()
        .filter(|(_, h)| **h >= 2)
        .map(|(i, h)| (i as f64 / 10., *h))
        .collect();
    let mut proposals = vec![];
    // Only trust overlapping chains with repeated picture support in the missing prefix.
    let pts = points(f, p);
    for (a, b) in propose(f, p, &[]) {
        for &(x, y) in s {
            if x - a > 10.
                && b - x > 30.
                && b < y + 5.
                && pts
                    .iter()
                    .filter(|&&(t, h)| {
                        h > 0
                            && t >= a
                            && t < x - 2.
                            && ((t - a) % 15.).min(15. - (t - a) % 15.) <= 1.25
                    })
                    .count()
                    >= 2
            {
                proposals.push((a, x));
            }
        }
    }
    for &(x, y) in s {
        // Two-minute block followed by a short return bumper, both separated by strong fades.
        if dark(y) && !known.iter().any(|&(a, _)| a >= y && a < y + 150.) {
            for &(t, h) in &quiet {
                if h == 4
                    && (t - y - 120.).abs() < 2.
                    && dark(t)
                    && active(f, y, t)
                    && quiet.iter().any(|&(u, _)| {
                        u > y + 10.
                            && u < t - 10.
                            && quiet
                                .iter()
                                .any(|&(v, _)| v < t - 10. && v - u >= 4. && v - u <= 32.)
                    })
                {
                    if let Some(&(z, _)) = quiet
                        .iter()
                        .find(|&&(z, g)| g == 4 && z - t > 3. && z - t < 9. && dark(z))
                    {
                        proposals.push((y, z));
                    }
                }
            }
        }
        if strong(x)
            && m.iter()
                .any(|r| r["reason"] == "spot_cadence_review" && end(r) == x)
        {
            for &(t, h) in &quiet {
                if h == 4
                    && x - t > 32.
                    && x - t < 39.
                    && dark(t)
                    && quiet.iter().any(|&(z, _)| z - t > 3. && z - t < 7.)
                {
                    proposals.push((t, x));
                }
            }
        }
    }
    for (a, b) in proposals {
        if !extra.iter().chain(s).any(|&(x, y)| x < b && y > a) {
            extra.push((a, b));
        }
    }
    extra
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dark_scene_not_a_break() {
        let mut f = vec![Frame::default(); 320];
        let mut p = vec![0; 1600];
        for t in [10, 40, 70, 100, 130] {
            p[t * 10] = 3;
            f[t * 2 - 1].tile = 1;
            f[t * 2 + 1].tile = 1;
        }
        assert!(propose(&f, &p, &[]).is_empty());
        for r in &mut f {
            r.tile = 1
        }
        for t in [10, 40, 70, 100, 130] {
            f[t * 2].tile = 0;
        }
        assert!(propose(&f, &p, &[]).is_empty(), "static cadence");
        for (i, r) in f.iter_mut().enumerate() {
            if r.tile != 0 {
                r.tile = 65535 << (i % 10 * 8);
            }
        }
        assert_eq!(propose(&f, &p, &[]), vec![(10., 130.)]);
        assert!(propose(&f, &p, &[(12., 105.)]).is_empty());
    }
    #[test]
    fn isolated_return_is_not_a_break() {
        let mut f = vec![Frame::default(); 400];
        let mut p = vec![0; 2000];
        for (i, r) in f.iter_mut().enumerate() {
            r.tile = 65535 << (i % 10 * 8);
        }
        for t in [20, 140, 145] {
            f[t * 2].tile = 0;
            p[t * 10] = 4;
        }
        assert!(run(&f, &p, &[(0., 20.)], &[]).is_empty());
    }
}
