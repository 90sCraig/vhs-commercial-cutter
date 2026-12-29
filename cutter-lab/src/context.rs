//! Evaluate runs of adjacent spots as a unit. No station, show or source identifiers.
use serde_json::{Value as V, json};
#[derive(Clone, Copy)]
struct Cut {
    t: f64,
    s: u64,
}
#[derive(Clone)]
struct Chain {
    ids: Vec<usize>,
    score: f64,
}
fn num(v: &V, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_default()
}
fn strength(s: u64) -> f64 {
    match s {
        4 => 2.0,
        3 => 1.3,
        2 => 1.45,
        _ => -0.7,
    }
}
fn timing(d: f64) -> Option<f64> {
    [
        (30., 2.7),
        (15., 2.1),
        (60., 1.2),
        (20., 1.1),
        (10., 0.8),
        (45., 0.8),
    ]
    .into_iter()
    .filter_map(|(clock, v)| {
        let err = (d - clock).abs();
        (err <= 0.95).then_some(v - err * 2.4)
    })
    .max_by(f64::total_cmp)
}
// Work with source-clock rows after the legacy JSON polarity inversion.
pub fn refine(rows: &mut Vec<V>, evidence: &V) -> Result<(), String> {
    let origin = evidence[0].as_f64().ok_or("Missing scan offset")?;
    let mut c = Vec::new();
    for pair in evidence[2].as_array().ok_or("Missing transitions")? {
        c.push(Cut {
            t: origin + pair[0].as_f64().ok_or("Invalid transition")?,
            s: pair[1].as_u64().ok_or("Invalid confidence")?,
        });
    }
    let gaps: Vec<_> = evidence[3]
        .as_array()
        .ok_or("Missing fades")?
        .iter()
        .filter_map(|x| {
            let (a, b) = (x[0].as_f64()?, x[1].as_f64()?);
            (b - a > 2.5).then_some((origin + a, origin + b))
        })
        .collect();
    let mut spans = Vec::new();
    // Find paths with consecutive spot clocks, allowing an internal scene or dip to black.
    for i in 0..c.len() {
        if c[i].s == 1 {
            continue;
        }
        let stop = c.partition_point(|x| x.t <= c[i].t + 270.);
        let mut best = vec![None; stop - i];
        best[0] = Some(Chain {
            ids: vec![i],
            score: strength(c[i].s),
        });
        for j in i + 1..stop {
            for k in (i..j).rev() {
                let d = c[j].t - c[k].t;
                if d > 61. {
                    break;
                }
                let Some(value) = timing(d) else { continue };
                let Some(path) = &best[k - i] else { continue };
                if gaps.iter().any(|&(a, b)| a < c[j].t && b > c[k].t) {
                    continue;
                }
                if c[k].s == 1 && c[j].s == 1 {
                    continue;
                }
                let inside = &c[k + 1..j];
                let strong = inside.iter().filter(|p| p.s == 4).count();
                if strong > 1 || (strong > 0 && (c[k].s == 1 || c[j].s == 1)) {
                    continue;
                }
                let score = path.score + value + strength(c[j].s) - strong as f64 * 1.5;
                if best[j - i].as_ref().is_none_or(|p| p.score < score) {
                    let mut ids = path.ids.clone();
                    ids.push(j);
                    best[j - i] = Some(Chain { ids, score })
                }
            }
            let Some(path) = &best[j - i] else { continue };
            let (a, b) = (c[i].t, c[j].t);
            if c[j].s == 1 || b - a < 44. || path.ids.len() < 3 {
                continue;
            }
            let hard = path.ids.iter().filter(|&&idx| c[idx].s > 1).count();
            let fades = path
                .ids
                .iter()
                .filter(|&&idx| matches!(c[idx].s, 2 | 4))
                .count();
            let anchor = rows
                .iter()
                .any(|r| r["keep"] == true && num(r, "end").min(b) - num(r, "start").max(a) > 9.);
            if hard < 3
                || fades == 0
                || path.score < 8.0
                || (!anchor && (path.ids.len() < 4 || fades < 2 || path.score < 11.))
            {
                continue;
            }
            for pair in path.ids.windows(2) {
                let (u, v) = (c[pair[0]], c[pair[1]]);
                if (u.s == 1 || v.s == 1) && (path.ids.len() < 4 || fades < 2) {
                    continue;
                }
                spans.push((u.t, v.t));
            }
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    spans.dedup();
    // Each edge must earn its own place: overlapping paths must not vote
    // a whole stretch of dialogue into a break. Compare cut frequency with
    // the surrounding minute; a fade alone does not establish an ad.
    let scene_times: Vec<f64> = evidence[4]
        .as_array()
        .ok_or("Missing scene evidence")?
        .iter()
        .map(|p| p[0].as_f64().map(|t| origin + t).ok_or("Bad scene time"))
        .collect::<Result<_, _>>()?;
    let limit = origin + evidence[1].as_f64().ok_or("Invalid window")?;
    let supported = |u: f64, v: f64| {
        let duration = v - u;
        let fade = |t: f64| {
            c.iter()
                .any(|p| matches!(p.s, 2 | 4) && (p.t - t).abs() < 0.3)
        };
        let edge = |t: f64| c.iter().any(|p| p.s > 1 && (p.t - t).abs() < 0.3);
        let inner = c
            .iter()
            .filter(|p| p.s > 1 && p.t > u + 0.6 && p.t < v - 0.6)
            .count();
        let count = |a: f64, b: f64| scene_times.iter().filter(|&&t| t > a && t < b).count() as f64;
        let left = (u - 30.).max(origin);
        let right = (v + 30.).min(limit);
        let nearby = (count(left, u) + count(v, right)) / (u - left + right - v).max(1.);
        let rate = count(u + 0.5, v - 0.5) / duration;
        let paired = fade(u) && fade(v);
        let precise = [10., 15., 20., 30., 45., 60.]
            .iter()
            .any(|&d| (d - duration).abs() < 0.4);
        let high = rate >= (nearby * 0.8).clamp(0.38, 0.65);
        let corroborated = paired && precise && rate >= 0.18 && duration >= 14.;
        let excess = inner > if duration >= 45. { 2 } else { 1 };
        let strong_pair = paired
            && precise
            && duration >= 14.
            && rate >= 0.60
            && inner <= 2
            && [u, v]
                .iter()
                .all(|t| c.iter().any(|p| p.s == 4 && (p.t - t).abs() < 0.25));
        strong_pair
            || !excess
                && (corroborated
                    || (high
                        && (fade(u)
                            || fade(v)
                            || (edge(u) && edge(v) && precise && duration >= 14. && rate > 0.55))
                        && (precise || rate > 0.7)))
    };
    let mut result = Vec::new();
    let group = rows
        .iter()
        .filter_map(|r| r["group"].as_u64())
        .max()
        .unwrap_or(0)
        + 1;
    for mut row in rows.drain(..) {
        let (a, b) = (num(&row, "start"), num(&row, "end"));
        // A locked camera by itself is not evidence of an advertising card.
        if row["reason"] == "slide_review"
            && !spans.iter().any(|&(u, v)| u < a + 0.6 && v > b - 0.6)
        {
            row["keep"] = json!(false);
        }
        if row["keep"] == true
            || !matches!(
                row["reason"].as_str(),
                Some("program" | "irregular_review" | "spot_cadence_review")
            )
        {
            result.push(row);
            continue;
        }
        let mut at = a;
        for &(u, v) in &spans {
            if v <= at
                || u >= b
                || u < a - 1.
                || v > b + 1.
                || v.min(b) - u.max(at) < 8.
                || u < at - 1.
            {
                continue;
            }
            let x = if u - at < 0.3 { at } else { u };
            let y = if b - v < 0.3 { b } else { v };
            if x > at {
                let mut r = row.clone();
                r["start"] = json!(at);
                r["end"] = json!(x);
                result.push(r)
            }
            let keep = supported(u, v);
            let reason = if keep {
                "break_context_review"
            } else {
                "timing_only_review"
            };
            result.push(json!({"start":x,"end":y,"reason":reason,"keep":keep,"group":group+result.len() as u64}));
            at = y;
        }
        if at < b {
            row["start"] = json!(at);
            result.push(row)
        }
    }
    // Score a bounded block once. Freeze seeds before bridging so recovered
    // spans cannot recruit more material in the next pass.
    let seed = |r: &V| {
        r["keep"] == true
            && !matches!(
                r["reason"].as_str(),
                Some("slide_review" | "gap_tag_review" | "short_id_review")
            )
    };
    let mut rescue = vec![false; result.len()];
    for (i, r) in result.iter().enumerate() {
        if r["reason"] != "timing_only_review" {
            continue;
        }
        let a = num(r, "start");
        for j in i..result.len() {
            let b = num(&result[j], "end");
            let d = b - a;
            if d > 91. || result[j]["reason"] != "timing_only_review" {
                break;
            }
            let left = i > 0 && seed(&result[i - 1]);
            let right = j + 1 < result.len() && seed(&result[j + 1]);
            if !left && !right {
                continue;
            }
            let fade = |t: f64| {
                c.iter()
                    .any(|p| matches!(p.s, 2 | 4) && (p.t - t).abs() < 0.35)
            };
            let close = |t: f64| c.iter().any(|p| p.s > 1 && (p.t - t).abs() < 0.35);
            let activity = scene_times
                .iter()
                .filter(|&&t| t > a + 0.5 && t < b - 0.5)
                .count() as f64
                / d;
            let clocks = [15., 20., 30., 40., 45., 60., 75., 90.];
            let regular = clocks.iter().any(|&n| (n - d).abs() < 0.85);
            let bookended = left && right && close(a) && close(b) && d <= 61.;
            let outward = (left && fade(b)) || (right && fade(a));
            // Two consecutive spots may share a strong fade while the outer
            // join is a hard edit. Require independent evidence in both halves.
            let pair = j == i + 1
                && fade(num(r, "end"))
                && ((right && fade(b)) || (left && fade(a)))
                && result[i..=j].iter().all(|part| {
                    let u = num(part, "start");
                    let v = num(part, "end");
                    timing(v - u).is_some_and(|score| score >= 1.)
                        && scene_times
                            .iter()
                            .filter(|&&t| t > u + 0.5 && t < v - 0.5)
                            .count() as f64
                            >= (v - u) * 0.30
                });
            let shared = |t: f64| c.iter().any(|p| p.s == 4 && (p.t - t).abs() < 0.25);
            let adjoining = i == j
                && activity >= 0.32
                && d >= 14.
                && ((right && shared(b)) || (left && shared(a)));
            if regular
                && (adjoining || pair || bookended || outward || (fade(a) && fade(b)))
                && activity >= 0.12
                && result[i..=j].iter().all(|part| {
                    let u = num(part, "start");
                    let v = num(part, "end");
                    let cuts = c
                        .iter()
                        .filter(|p| p.s > 1 && p.t > u + 0.75 && p.t < v - 0.75)
                        .count();
                    cuts <= 2
                        && scene_times
                            .iter()
                            .filter(|&&t| t > u + 0.4 && t < v - 0.4)
                            .count()
                            >= 2
                })
            {
                rescue[i..=j].fill(true);
            }
        }
    }
    for (r, yes) in result.iter_mut().zip(rescue) {
        if yes {
            r["keep"] = json!(true);
            r["reason"] = json!("break_context_review");
        }
    }
    *rows = result;
    Ok(())
}
