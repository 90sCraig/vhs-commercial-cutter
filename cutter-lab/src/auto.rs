//! Additions only. Split a rejected interval rather than stretching a taught spot.
use super::*;
fn n(x: &V) -> f64 {
    x.as_f64().unwrap()
}
fn near(x: f64, d: &[f64]) -> bool {
    d.iter().any(|v| (x - v).abs() <= 0.8)
}
fn paired(w: &[V], t: f64) -> bool {
    w.iter().any(|v| {
        v[2].as_array()
            .unwrap()
            .iter()
            .any(|j| j[1] == 4 && (n(&v[0]) + n(&j[0]) - t).abs() < 0.15)
    })
}
pub fn apply(rows: &mut Vec<V>, w: &[V]) {
    let original = rows.clone();
    let mut next = Vec::new();
    for (i, r) in original.iter().enumerate() {
        if r["keep"] != false
            || r["reason"] != "program"
            || r["confirmed"] == true
            || r["teach"] == true
        {
            next.push(r.clone());
            continue;
        }
        let a = n(&r["start"]);
        let b = n(&r["end"]);
        let mut mid = r.clone();
        let mut before = None;
        let mut after = None;
        if let Some(p) = i.checked_sub(1).map(|j| &original[j])
            && p["keep"] == true
            && p["reason"] == "short_id_review"
            && p["hardReturn"] != true
            && p["end"] == r["start"]
            && let Some(t) = p["tailEnd"].as_f64()
            && near(t - a, &[5., 10., 15.])
            && t < b - 1.
            && paired(w, a)
            && paired(w, n(&p["start"]))
        {
            before =
                Some(json!({"start":a,"end":t,"keep":true,"reason":"auto_id_review","group":0}));
            mid["start"] = json!(t);
        }
        if let Some(p) = original.get(i + 1)
            && p["keep"] == true
            && p["start"] == r["end"]
            && p["longFade"] == true
            && let Some(t) = p["earlier"].as_f64()
            && near(b - t, &[15., 30., 60.])
            && near(n(&p["end"]) - b, &[15., 30., 60.])
            && t > n(&mid["start"]) + 1.
        {
            after =
                Some(json!({"start":t,"end":b,"keep":true,"reason":"auto_spot_review","group":0}));
            mid["end"] = json!(t);
        }
        next.extend(before);
        next.push(mid);
        next.extend(after);
    }
    *rows = next;
}
pub fn plan(rows: &mut Vec<V>, w: &[V]) {
    for hint in rescue::detect(rows, w) {
        rows[hint.first]["earlier"] = json!(hint.from);
        rows[hint.first]["longFade"] = json!(hint.long);
        rows[hint.first]["evidence"] = json!(hint.cue);
        if let Some(t) = hint.to {
            rows[hint.last]["tailEnd"] = json!(t);
            rows[hint.last]["hardReturn"] = json!(true)
        }
    }
    for (idx, t) in bench::tails(rows, w) {
        rows[idx]["tailEnd"] = json!(t);
    }
    for (a, b) in bench::suggest(rows, w) {
        let t = rows[b]["start"].clone();
        for r in &mut rows[a..b] {
            r["reason"] = json!("lead_in_review");
            r["alternative"] = t.clone()
        }
    }
    apply(rows, w);
}
#[test]
fn requires_corroboration() {
    let mut rows = vec![
        json!({"start":0,"end":5,"reason":"short_id_review","keep":true,"tailEnd":15}),
        json!({"start":5,"end":100,"keep":false,"reason":"program"}),
        json!({"start":100,"end":130,"keep":true,"earlier":70}),
    ];
    let old = rows.clone();
    apply(&mut rows, &[]);
    assert_eq!(rows, old);
    rows[2]["longFade"] = json!(true);
    apply(&mut rows, &[json!([0, 130, [[0, 4], [5, 4]]])]);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[2]["start"], 15.);
    assert_eq!(rows[2]["end"], 70.);
    assert_eq!(rows[0], old[0]);
}
