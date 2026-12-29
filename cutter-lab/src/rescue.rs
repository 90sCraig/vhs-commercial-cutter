//! Review-only extensions, using local evidence rather than station, brand or tape rules.
use super::*;
fn n(v: &V) -> f64 {
    v.as_f64().unwrap()
}
#[derive(Debug)]
pub struct Rescue {
    pub long: bool,
    pub first: usize,
    pub last: usize,
    pub from: f64,
    pub to: Option<f64>,
    pub cue: &'static str,
}
fn cadence(d: f64) -> bool {
    [15., 30., 60., 90.].iter().any(|v| (d - v).abs() < 1.5)
}
pub fn detect(rows: &[V], ws: &[V]) -> Vec<Rescue> {
    let mut proposals = vec![];
    let mut i = 0;
    while i < rows.len() {
        if rows[i]["keep"] != true {
            i += 1;
            continue;
        }
        let first = i;
        while i < rows.len() && rows[i]["keep"] == true {
            i += 1
        }
        let last = i - 1;
        if first == 0 || rows[first - 1]["reason"] != "program" {
            continue;
        }
        let a = n(&rows[first]["start"]);
        let b = n(&rows[last]["end"]);
        let Some(w) = ws.iter().max_by(|x, y| {
            let margin = |v: &V| (a - n(&v[0])).min(n(&v[0]) + n(&v[1]) - a);
            margin(x).total_cmp(&margin(y))
        }) else {
            continue;
        };
        let offset = n(&w[0]);
        let Some(sc) = w[4].as_array() else { continue };
        let joins = w[2].as_array().unwrap();
        let pos = |v: &V| offset + n(&v[0]);
        if !joins
            .iter()
            .any(|j| (pos(j) - a).abs() < 0.20 && n(&j[1]) >= 2.)
        {
            continue;
        }
        let Some(prev) = w[3]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|p| offset + n(&p[1]) < a - 2.)
        else {
            continue;
        };
        let x = pos(prev);
        let y = offset + n(&prev[1]);
        let span = a - y;
        if y < n(&rows[first - 1]["start"]) + 1. || !cadence(span) {
            continue;
        }
        let count = |l: f64, h: f64| {
            sc.iter()
                .filter(|s| pos(s) > l && pos(s) < h && n(&s[1]) >= 12.)
                .count()
        };
        let activity = count(y + 0.25, a - 0.25);
        let long = x + 1.5 <= y && activity >= 4;
        let sparse = x + 1. > y
            && span > 25.
            && activity >= 5
            && x - offset > 20.
            && count(x - 20., x) <= 2
            && joins
                .iter()
                .any(|j| pos(j) > a && pos(j) < a + 60. && n(&j[1]) == 4.)
            && !joins
                .iter()
                .any(|j| pos(j) > y && pos(j) < a - 0.2 && n(&j[1]) >= 2.);
        if !(long || sparse) {
            continue;
        }
        // A fade-poor return may have only a hard cut. Require a true measured scene transition, never infer the out from the clock alone.
        let mut to = None;
        if long
            && i < rows.len()
            && rows[i]["reason"] == "program"
            && n(&rows[i]["end"]) > b + 32.
            && cadence(b - a)
            && count(b + 0.5, b + 29.) >= 2
            && joins
                .iter()
                .any(|j| (pos(j) - b).abs() < 0.2 && n(&j[1]) >= 2.)
        {
            to = sc
                .iter()
                .filter(|s| (pos(s) - b - 30.).abs() < 0.8 && n(&s[1]) >= 10.)
                .map(pos)
                .next();
        }
        proposals.push(Rescue {
            long,
            first,
            last,
            from: y,
            to,
            cue: if long {
                "long fade + spot rhythm"
            } else {
                "quiet lead-in + scene burst"
            },
        });
    }
    proposals
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_invented_return() {
        let rows = vec![
            json!({"start":0,"end":100,"reason":"program","keep":false}),
            json!({"start":100,"end":160,"keep":true}),
            json!({"start":160,"end":240,"reason":"program","keep":false}),
        ];
        let mut w = json!([
            0,
            240,
            [[100, 2], [160, 2]],
            [[67, 70]],
            [[73, 16], [80, 18], [86, 21], [90, 18], [166, 18], [179, 14]]
        ]);
        let check = |w: &V| detect(&rows, std::slice::from_ref(w));
        assert!(check(&w)[0].to.is_none());
        w[4].as_array_mut().unwrap().push(json!([190.1, 15]));
        assert_eq!(check(&w)[0].to, Some(190.1));
        w[4] = json!([]);
        assert!(check(&w).is_empty());
    }
}
