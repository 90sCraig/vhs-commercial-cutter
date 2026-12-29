use super::*;
// A returning title can recur many times on one capture. Match a sequence,
// not just the black frame. Require two temporally distinct corroborations.
fn anchors(f: &[Frame], d: &[usize], s: &[(f64, f64)], tail: bool) -> Vec<f64> {
    let mut candidates = Vec::new();
    for &i in d {
        let t = i as f64 / 2.;
        if !s.iter().any(|&(a, b)| {
            if tail {
                b - 2. < t && t < b + 120.
            } else {
                a - 120. < t && t < a + 2.
            }
        }) {
            continue;
        }
        let j = if tail { i.saturating_sub(9) } else { i + 3 };
        if j > 0
            && j + 9 <= f.len()
            && changing(&f[j..j + 8])
            && f[j..j + 8].iter().all(|r| r.tile.count_ones() > 8)
        {
            candidates.push((i, j));
        }
    }
    let mut found = Vec::new();
    for &(i, j) in &candidates {
        let mut first = None;
        for &(u, w) in &candidates {
            if i.abs_diff(u) < 600 {
                continue;
            }
            if (w - 1..=w + 1).any(|l| {
                (0..8)
                    .map(|v| (f[j + v].tile ^ f[l + v].tile).count_ones())
                    .sum::<u32>()
                    <= 90
            }) {
                if u - *first.get_or_insert(u) > 600 {
                    found.push(i as f64 / 2.);
                    break;
                }
            }
        }
    }
    found
}
pub(super) fn extend(f: &[Frame], mut s: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    s.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut runs: Vec<(f64, f64)> = vec![];
    for (a, b) in s {
        if let Some(last) = runs.last_mut() {
            if a <= last.1 {
                last.1 = last.1.max(b);
                continue;
            }
        }
        runs.push((a, b))
    }
    let d: Vec<_> = (1..f.len())
        .filter(|&i| f[i].tile == 0 && f[i - 1].tile != 0)
        .collect();
    let head = anchors(f, &d, &runs, false);
    let tail = anchors(f, &d, &runs, true);
    let mut groups: Vec<(f64, f64)> = vec![];
    for (a, b) in runs {
        if let Some(last) = groups.last_mut() {
            if a - last.1 < 10. && tail.iter().any(|&t| b <= t && t < b + 120.) {
                last.1 = b;
                continue;
            }
        }
        groups.push((a, b))
    }
    let mut out = vec![];
    let mut prev = 0.;
    for (i, &(a, b)) in groups.iter().enumerate() {
        let next = groups.get(i + 1).map_or(f.len() as f64 / 2., |r| r.0);
        let mut left = a;
        let mut right = b;
        let unique = |mut it: Vec<f64>| if it.len() == 1 { it.pop() } else { None };
        if let Some(t) = unique(
            tail.iter()
                .copied()
                .filter(|&t| b < t && t < b + 120. && t + 0.5 < next)
                .collect(),
        ) {
            if t - b < 30.
                || (active(f, b, t)
                    && (head.iter().any(|&h| h > prev && h <= a && a - h < 30.)
                        || d.iter()
                            .any(|&x| x as f64 / 2. > b + 5. && (x as f64 / 2.) < t - 5.)))
            {
                right = t + 0.5;
            }
        }
        if let Some(t) = unique(
            head.iter()
                .copied()
                .filter(|&t| prev < t && a - 120. < t && t + 0.5 < a)
                .collect(),
        ) {
            left = t + 0.5;
        } else if right > b {
            if let Some(t) = unique(
                d.iter()
                    .filter_map(|&x| {
                        let t = x as f64 / 2.;
                        (prev < t
                            && a - 60. < t
                            && t < a - 3.
                            && f[x..x + 3].iter().all(|r| r.tile == 0))
                        .then_some(t)
                    })
                    .collect(),
            ) {
                left = t + 0.5;
            }
        }
        if a - left >= 30. && !active(f, left, a) {
            left = a;
        }
        if left < a || right > b {
            out.push((left, right))
        }
        prev = right;
    }
    out
}
#[test]
fn distinct_repeats() {
    let mut f = vec![Frame::default(); 3000];
    let mut s = vec![];
    let mut d = vec![];
    for i in [500, 1400, 2300] {
        for r in &mut f[i - 10..i] {
            r.tile = 65535;
        }
        d.push(i);
        s.push((i as f64 / 2. - 60., i as f64 / 2. - 10.));
    }
    assert!(anchors(&f, &d[..2], &s, true).is_empty());
    assert!(extend(&f, s.clone()).is_empty(), "static title");
    for &i in &d {
        for (n, r) in f[i - 10..i].iter_mut().enumerate() {
            r.tile = if n % 2 == 0 { u128::MAX / 3 } else { u128::MAX };
        }
    }
    assert!(extend(&f, s.clone()).is_empty(), "flat changes");
    for &i in &d {
        for (n, r) in f[i - 10..i].iter_mut().enumerate() {
            r.tile = 65535 << (n * 8);
        }
    }
    assert_eq!(anchors(&f, &d, &s, true).len(), 3);
    assert_eq!(extend(&f, s).len(), 3);
}
