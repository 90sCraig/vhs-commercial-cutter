//! Local transition evidence only. No archive, labels or detector outputs at runtime.
use super::*;
type Frame = [u64; 10];
fn val(x: &V) -> f64 {
    x.as_f64().unwrap()
}
#[derive(Clone)]
struct Profile {
    corners: [u64; 4],
    bars: [u64; 4],
    tiles: [u8; 64],
    motion: u32,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            tiles: [0; 64],
            bars: [0; 4],
            corners: [0; 4],
            motion: 0,
        }
    }
}
fn profile(f: &[Frame]) -> Profile {
    let mut p = Profile::default();
    for j in 0..4 {
        let mut bars: Vec<_> = f.iter().map(|r| r[j + 4]).collect();
        bars.sort_unstable();
        p.bars[j] = bars[bars.len() / 2];
        for bit in 0..64 {
            if f.iter().filter(|r| r[j] & (1 << bit) != 0).count() * 5 >= f.len() * 4 {
                p.corners[j] |= 1 << bit
            }
        }
    }
    for j in 0..64 {
        p.tiles[j] = (f
            .iter()
            .map(|r| (r[8 + j / 32] >> (j % 32 * 2)) & 3)
            .sum::<u64>()
            * 10
            / f.len() as u64) as u8;
    }
    for r in &f[1..] {
        p.motion += (r[8] ^ f[0][8]).count_ones() + (r[9] ^ f[0][9]).count_ones()
    }
    p
}
fn distance(a: &Profile, b: &Profile) -> u32 {
    a.tiles
        .iter()
        .zip(b.tiles)
        .map(|(x, y)| x.abs_diff(y) as u32)
        .sum::<u32>()
        / 64
}
// Require a consistent edge mask in moving footage; a still sponsor card alone isn't a bug.
fn bug(a: &Profile, b: &Profile) -> bool {
    (0..4).any(|j| {
        let x = a.corners[j];
        let y = b.corners[j];
        a.motion > 110 && x.count_ones() >= 5 && (x & y).count_ones() * 3 < x.count_ones()
    })
}
fn geometry(a: &Profile, b: &Profile) -> bool {
    (0..2).any(|j| {
        a.bars[2 * j].abs_diff(b.bars[2 * j]) >= 3
            && a.bars[2 * j + 1].abs_diff(b.bars[2 * j + 1]) >= 3
            && (a.bars[2 * j] > b.bars[2 * j]) == (a.bars[2 * j + 1] > b.bars[2 * j + 1])
    })
}
fn weight(events: usize, seconds: f64) -> f64 {
    (3. * seconds / (60. * events.max(1) as f64)).clamp(0.2, 1.)
}
struct Local {
    f: Vec<Frame>,
    start: f64,
    weights: [f64; 3],
}
impl Local {
    fn new(w: &V) -> Self {
        let f: Vec<Frame> = serde_json::from_value(w[5].clone()).unwrap();
        let mut g = 0;
        let mut b = 0;
        let mut prev = None;
        for c in f.chunks_exact(12) {
            let now = profile(c);
            if let Some(ref a) = prev {
                g += geometry(a, &now) as usize;
                b += (bug(a, &now) || bug(&now, a)) as usize
            }
            prev = Some(now)
        }
        let d = val(&w[1]);
        Self {
            f,
            start: val(&w[0]),
            weights: [
                weight(w[4].as_array().unwrap().len(), d),
                weight(g, d),
                weight(b, d),
            ],
        }
    }
    fn at(&self, t: f64) -> Option<Profile> {
        let i = ((t - self.start) * 2.).round() as usize;
        if i < 6 {
            return None;
        }
        Some(profile(self.f.get(i - 6..i + 6)?))
    }
    fn rate(&self, w: &V, t: f64, incoming: bool) -> Option<V> {
        let dir = if incoming { 1. } else { -1. };
        let outside = self.at(t - 3.5 * dir)?;
        let inside = self.at(t + 3.5 * dir)?;
        let far = self.at(t - 12. * dir)?;
        let mut cues = vec![];
        let mut score = 0.;
        let mut visual = false;
        if w[3]
            .as_array()?
            .iter()
            .any(|p| ((val(&p[0]) + val(&p[1])) / 2. + self.start - t).abs() < 0.45)
        {
            cues.push("fade");
            score += 1.
        }
        if w[2]
            .as_array()?
            .iter()
            .any(|p| p[1] == 4 && (val(&p[0]) + self.start - t).abs() < 0.45)
        {
            cues.push("paired silence");
            score += 0.55
        }
        if w[4]
            .as_array()?
            .iter()
            .any(|p| val(&p[1]) >= 12. && (val(&p[0]) + self.start - t).abs() < 0.45)
        {
            cues.push("scene");
            score += self.weights[0]
        }
        if geometry(&outside, &inside) && !geometry(&outside, &far) {
            cues.push("framing");
            score += self.weights[1];
            visual = true
        }
        if bug(&outside, &inside)
            && (0..4).any(|j| {
                let x = outside.corners[j];
                (x & far.corners[j]).count_ones() >= 4
                    && (x & inside.corners[j]).count_ones() * 3 < x.count_ones()
            })
        {
            cues.push("persistent corner");
            score += self.weights[2];
            visual = true
        }
        if distance(&outside, &far) <= 4 && distance(&inside, &far) >= 9 {
            cues.push("picture profile");
            score += 0.45
        }
        Some(json!({"time":t,"score":(score*100.).round()/100.,"signals":cues,"visual":visual}))
    }
}
// A brief tag bracketed by fades, followed by a corner pattern sustained into the return.
// A single geometry change can be a title animation. Don't automatically pull in a lead-in.
fn short_tag(incoming: bool, span: f64, current: &V, best: &V) -> bool {
    let cue = |v: &V, s: &str| {
        v["signals"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == s))
    };
    !incoming
        && (4.15..=5.85).contains(&span)
        && cue(current, "fade")
        && cue(best, "fade")
        && cue(best, "persistent corner")
        && !cue(current, "persistent corner")
        && (cue(best, "framing") || cue(best, "paired silence"))
        && val(&best["score"]) >= 2.0
        && val(&best["score"]) > val(&current["score"]) + 0.35
}
#[test]
fn avoid_scene_and_title_contamination() {
    let current = json!({"signals":["fade"],"score":1.});
    let mut best = json!({"signals":["fade","framing","persistent corner"],"score":2.5});
    assert!(short_tag(false, 5., &current, &best));
    assert!(!short_tag(true, 5., &current, &best));
    assert!(!short_tag(false, 10., &current, &best));
    best["signals"] = json!(["fade", "framing"]);
    assert!(!short_tag(false, 5., &current, &best));
    best["signals"] = json!(["fade", "paired silence", "persistent corner"]);
    assert!(short_tag(false, 5., &current, &best));
    assert!(!short_tag(false, 5., &best, &best));
}
pub fn refine(rows: &mut Vec<V>, windows: &[V]) {
    let locals: Vec<_> = windows.iter().map(Local::new).collect();
    let mut extra = vec![];
    for i in 1..rows.len() {
        let (l, r) = (&rows[i - 1], &rows[i]);
        if l["keep"] == r["keep"] || l["end"] != r["start"] {
            continue;
        }
        let incoming = r["keep"] == true;
        let edge = val(&r["start"]);
        let row = if incoming { i } else { i - 1 };
        let adjacent = if incoming { l } else { r };
        let dir = if incoming { -1. } else { 1. };
        let Some((w, local)) = windows.iter().zip(&locals).max_by(|(a, _), (b, _)| {
            let margin = |w: &V| (edge - val(&w[0])).min(val(&w[0]) + val(&w[1]) - edge);
            margin(a).total_cmp(&margin(b))
        }) else {
            continue;
        };
        let Some(current) = local.rate(w, edge, incoming) else {
            continue;
        };
        let mut info =
            json!({"current":current,"weights":local.weights.map(|v|(v*100.).round()/100.)});
        let mut options = vec![];
        if adjacent["reason"] == "program"
            && rows[row]["earlier"].is_null()
            && rows[row]["tailEnd"].is_null()
            && !rows[row]["reason"]
                .as_str()
                .unwrap_or("")
                .starts_with("auto_")
        {
            for j in w[2].as_array().unwrap() {
                let t = val(&j[0]) + local.start;
                let span = (t - edge) * dir;
                if ![5., 10., 15., 20., 30.]
                    .iter()
                    .any(|d| (span - d).abs() <= 0.85)
                    || t <= val(&adjacent["start"]) + 1.
                    || t >= val(&adjacent["end"]) - 1.
                {
                    continue;
                }
                if let Some(candidate) = local.rate(w, t, incoming)
                    && candidate["visual"] == true
                    && val(&candidate["score"]) >= 1.4
                    && val(&candidate["score"]) > val(&current["score"]) + 0.35
                {
                    options.push(candidate)
                }
            }
        }
        options.sort_by(|a, b| val(&b["score"]).total_cmp(&val(&a["score"])));
        if let Some(best) = options.first()
            && options
                .get(1)
                .is_none_or(|b| val(&b["score"]) + 0.35 < val(&best["score"]))
        {
            let t = val(&best["time"]);
            let signals = best["signals"].as_array().unwrap();
            info["candidate"] = best.clone();
            let tag = short_tag(incoming, t - edge, &current, best);
            if tag
                || (signals.contains(&json!("fade"))
                    && signals.contains(&json!("paired silence"))
                    && signals.len() >= 4
                    && val(&best["score"]) >= 2.6
                    && val(&current["score"]) < 1.
                    && (t - edge).abs() < 16.)
            {
                extra.push((
                    i,
                    incoming,
                    t,
                    edge,
                    best.clone(),
                    tag,
                    info["weights"].clone(),
                ));
                info.as_object_mut().unwrap().remove("candidate");
            }
        }
        rows[row][if incoming { "pictureIn" } else { "pictureOut" }] = info;
    }
    for (i, incoming, t, edge, proof, tag, weights) in extra.into_iter().rev() {
        let n = if incoming { i - 1 } else { i };
        if rows[n]["keep"] != false
            || t <= val(&rows[n]["start"]) + 1.
            || t >= val(&rows[n]["end"]) - 1.
        {
            continue;
        }
        rows[n][if incoming { "end" } else { "start" }] = json!(t);
        let mut add = json!({"keep":true,"reason":"auto_picture_review","group":0,"start":t.min(edge),"end":t.max(edge)});
        add[if incoming { "pictureIn" } else { "pictureOut" }] =
            json!({"current":proof,"weights":weights,"shortTag":tag});
        rows.insert(i, add)
    }
}
#[test]
fn protect_or_extend() {
    // Same scene cue with and without a sustained geometry change.
    for (bar, expect) in [(0, 2), (5, 3)] {
        let mut frames = vec![[0u64; 10]; 200];
        for f in &mut frames[..80] {
            f[4] = bar;
            f[5] = bar;
        }
        let mut rows = vec![
            json!({"start":0.,"end":50.,"keep":false,"reason":"program"}),
            json!({"start":50.,"end":100.,"keep":true,"reason":"paired_spots"}),
        ];
        let w = json!([0., 100., [[40., 4]], [[39.9, 40.1]], [[40., 22.]], frames]);
        refine(&mut rows, &[w]);
        assert_eq!(rows.len(), expect);
        if expect == 3 {
            assert_eq!(rows[1]["start"], 40.);
            assert_eq!(rows[1]["end"], 50.);
            assert_eq!(rows[1]["keep"], true);
            assert_eq!(rows[0]["end"], rows[1]["start"]);
        }
    }
}
#[test]
fn noise_is_discounted() {
    assert!(weight(90, 600.) < weight(8, 600.));
    let mut a = Profile::default();
    let b = Profile::default();
    a.bars[0] = 5;
    assert!(!geometry(&a, &b));
    a.bars[1] = 4;
    assert!(geometry(&a, &b));
    a.corners[0] = 63;
    assert!(!bug(&a, &b));
    a.motion = 200;
    assert!(bug(&a, &b));
}
