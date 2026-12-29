//! Plan break envelopes from the complete measurement window before slotting spots.
use serde_json::{Value as V, json};
type Span = (f64, f64);
fn n(v: &V, k: &str) -> f64 {
    v[k].as_f64().unwrap()
}
fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Span> = Vec::new();
    for (a, b) in spans {
        if let Some(r) = out.last_mut()
            && a <= r.1 + 0.001
        {
            r.1 = r.1.max(b)
        } else {
            out.push((a, b))
        }
    }
    out
}
pub fn plan(rows: &[V], ev: &V) -> Result<Vec<Span>, String> {
    let offset = ev[0].as_f64().ok_or("Bad clock")?;
    let end = offset + ev[1].as_f64().ok_or("Bad length")?;
    let events = |i: usize| -> Result<Vec<Span>, String> {
        ev[i]
            .as_array()
            .ok_or("Missing measurements")?
            .iter()
            .map(|p| {
                Ok((
                    offset + p[0].as_f64().ok_or("Bad event")?,
                    p[1].as_f64().ok_or("Bad score")?,
                ))
            })
            .collect()
    };
    let cuts = events(2)?;
    let black = events(3)?;
    let scenes = events(4)?;
    let fades: Vec<_> = cuts
        .iter()
        .filter(|p| p.1 == 2. || p.1 == 4.)
        .map(|p| p.0)
        .collect();
    let count = |a: f64, b: f64| {
        scenes
            .partition_point(|p| p.0 < b)
            .saturating_sub(scenes.partition_point(|p| p.0 < a))
    };
    let dead = |a: f64, b: f64| {
        black
            .iter()
            .any(|&(x, y)| y + offset - x > 2.5 && x < b && y + offset > a)
    };
    let mut cores = vec![];
    // Overlapping fade triplets locate a pod even when short internal edits
    // defeat a spot-by-spot parse. Require support from the original scan.
    for (i, &a) in fades.iter().enumerate() {
        for (j, &b) in fades.iter().enumerate().skip(i + 2) {
            let d = b - a;
            if d > 121. {
                break;
            }
            if d < 44. || dead(a, b) {
                continue;
            }
            if (d - 15. * (d / 15.).round()).abs() > 0.85 {
                continue;
            }
            if !fades[i + 1..j].iter().any(|&t| {
                t - a >= 14.
                    && b - t >= 14.
                    && ((t - a) - 15. * ((t - a) / 15.).round()).abs() < 0.7
            }) {
                continue;
            }
            let coverage: f64 = rows
                .iter()
                .filter(|r| r["keep"] == true && r["reason"] != "slide_review")
                .map(|r| (n(r, "end").min(b) - n(r, "start").max(a)).max(0.))
                .sum();
            if coverage >= d * 0.45 && count(a + 0.5, b - 0.5) >= 6 {
                cores.push((a, b))
            }
        }
    }
    let mut plan = vec![];
    for (a, b) in union(cores) {
        if b - a > 360. {
            continue;
        }
        plan.push((a, b));
        // Allow station padding around a closing spot, but never walk past
        // the first fade and never infer the out point from duration alone.
        if let Some(&t) = fades.iter().find(|&&x| x > b + 1.)
            && [15., 30.].iter().any(|&d| (t - b - d).abs() <= 1.5)
            && t + 10. < end
            && !dead(b, t)
            && cuts.iter().any(|&(x, s)| s == 4. && (x - t).abs() < 0.12)
            && count(b + 0.5, t - 0.5) >= 5
            && count(t + 0.5, t + 10.) <= 2
            && !rows
                .iter()
                .any(|r| r["keep"] == true && n(r, "start") < t - 1. && n(r, "end") > b + 1.)
        {
            plan.push((b, t))
        }
        // Walk away from the pod only once. Look for an activity change from a
        // quiet program into a dense opening, or a fade back into slow material.
        for dir in [-1., 1.] {
            let inner = if dir < 0. { a } else { b };
            for width in [60., 30.] {
                let x = inner + dir * width;
                if x < offset + 15. || x > end - 15. {
                    continue;
                }
                let (u, v) = (x.min(inner), x.max(inner));
                if dead(u, v)
                    || rows.iter().any(|r| {
                        r["keep"] == true && n(r, "start") < v - 1. && n(r, "end") > u + 1.
                    })
                {
                    continue;
                }
                let density = count(u + 0.4, v - 0.4) as f64 / width;
                let (quiet, active) = if dir < 0. {
                    (count(x - 15., x - 0.6), count(x + 0.6, x + 15.))
                } else {
                    (count(x + 0.6, x + 15.), count(x - 15., x - 0.6))
                };
                if quiet > 3
                    || active < 6
                    || density < 0.43
                    || count(u + 1., u + width / 2.) < 3
                    || count(u + width / 2., v - 1.) < 3
                {
                    continue;
                }
                if fades.iter().any(|&t| {
                    t > u + 1. && t < v - 1. && ((t - u) - 15. * ((t - u) / 15.).round()).abs() > 1.
                }) {
                    continue;
                }
                let edge = scenes
                    .iter()
                    .filter(|p| (p.0 - x).abs() <= 0.65)
                    .min_by(|p, q| (p.0 - x).abs().total_cmp(&(q.0 - x).abs()))
                    .map(|p| p.0);
                if edge.is_none() && (quiet != 0 || active < 9 || density < 0.6) {
                    continue;
                }
                let t = edge.unwrap_or(x);
                plan.push((t.min(inner), t.max(inner)));
                break;
            }
        }
    }
    // Bridge brief interruptions only when surrounded by substantial runs.
    let runs = union(
        rows.iter()
            .filter(|r| r["keep"] == true && r["reason"] != "slide_review")
            .map(|r| (n(r, "start"), n(r, "end")))
            .collect(),
    );
    for p in runs.windows(2) {
        let ((l, a), (b, r)) = (p[0], p[1]);
        if a - l >= 40.
            && r - b >= 40.
            && (1.0..=12.).contains(&(b - a))
            && !dead(a, b)
            && [a, b]
                .iter()
                .all(|x| fades.iter().any(|t| (t - x).abs() < 0.35))
        {
            plan.push((a, b))
        }
    }
    union(plan).into_iter().map(Ok).collect()
}
pub fn apply(rows: &mut Vec<V>, plan: &[Span]) {
    let mut out = Vec::new();
    for row in rows.drain(..) {
        let mut at = n(&row, "start");
        let end = n(&row, "end");
        if row["keep"] == true
            || matches!(
                row["reason"].as_str(),
                Some("slide_review" | "framed_sponsor_review" | "open_tail_review")
            )
        {
            out.push(row);
            continue;
        }
        for &(a, b) in plan {
            let u = a.max(at);
            let v = b.min(end);
            if v - u < 0.25 {
                continue;
            }
            if u > at {
                let mut left = row.clone();
                left["start"] = json!(at);
                left["end"] = json!(u);
                out.push(left)
            }
            out.push(json!({"start":u,"end":v,"keep":true,"reason":"pod_edge_review","group":0}));
            at = v;
        }
        if at < end {
            let mut rest = row;
            rest["start"] = json!(at);
            out.push(rest)
        }
    }
    *rows = out;
}
