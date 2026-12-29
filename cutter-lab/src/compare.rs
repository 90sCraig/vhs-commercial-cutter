use super::*;
fn ranges(v: &V) -> R<Vec<(f64, f64)>> {
    let d = v["duration_s"].as_f64().ok_or("No duration")?;
    let mut out = vec![];
    let mut prev = 0.;
    for r in v["segments"].as_array().ok_or("Missing segments")? {
        let a = r["start"].as_f64().ok_or("Missing start")?;
        let b = r["end"].as_f64().ok_or("Missing end")?;
        if (a - prev).abs() > 0.15 || b <= a {
            return Err("Incomplete decisions".into());
        }
        if r["keep"].as_bool().ok_or("No decision")? {
            out.push((a, b))
        }
        prev = b;
    }
    if (d - prev).abs() > 0.3 {
        return Err("Incomplete scan".into());
    }
    Ok(out)
}
fn diff(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let len = |v: &[(f64, f64)]| v.iter().map(|(x, y)| y - x).sum::<f64>();
    let mut common = 0.;
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (x, y) = a[i];
        let (u, v) = b[j];
        common += (y.min(v) - x.max(u)).max(0.);
        if y <= v { i += 1 } else { j += 1 }
    }
    (len(a) + len(b) - 2. * common).max(0.)
}
fn hints(v: &V) -> Vec<V> {
    v["segments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            !r["pictureIn"]["candidate"].is_null()
                || !r["pictureOut"]["candidate"].is_null()
                || ["earlier", "alternative", "tailEnd"]
                    .iter()
                    .any(|k| !r[k].is_null())
        })
        .map(|r| {
            json!([
                r["start"],
                r["end"],
                r["earlier"],
                r["alternative"],
                r["tailEnd"],
                r["pictureIn"]["candidate"]["time"],
                r["pictureOut"]["candidate"]["time"]
            ])
        })
        .collect()
}
pub fn run(args: &[String]) -> R<()> {
    let mut ids = std::collections::HashSet::new();
    let mut files = vec![];
    for f in args {
        let path = fs::canonicalize(f).map_err(err)?;
        let id = stamp(path.to_str().ok_or("Invalid path")?)?;
        if !path.is_file() || !ids.insert(id) {
            return Err("Select distinct files".into());
        }
        files.push((path, format!("{id:016x}")));
    }
    if files.len() < 5 {
        return Err("Select at least five full captures".into());
    }
    let mut results = vec![];
    for (idx, (file, id)) in files.iter().enumerate() {
        let mut pair = vec![];
        for gpu in [true, false] {
            let mode = if gpu { "cuda_requested" } else { "cpu" };
            println!("{} of {} | {mode}", idx + 1, files.len());
            let mut cmd = Command::new(env::current_exe().map_err(err)?);
            cmd.arg(file).arg("--scan").env_remove("CUTTER_NVDEC");
            if gpu {
                cmd.env("CUTTER_NVDEC", "1");
            }
            if !cmd.status().map_err(err)?.success() {
                return Err(format!(
                    "{mode} scan failed. No paired result. CPU editing still available."
                ));
            }
            let r = read(
                &Path::new("CutterProjects")
                    .join(id)
                    .join(format!("analysis-{mode}.json")),
            )
            .ok_or("Missing result")?;
            if r["source_id"] != *id || r["mode"] != mode || r["version"] != 14 {
                return Err("Result mismatch".into());
            }
            pair.push(r);
        }
        let (g, c) = (&pair[0], &pair[1]);
        if g["duration_s"] != c["duration_s"] {
            return Err("Different source durations".into());
        }
        let delta = diff(&ranges(g)?, &ranges(c)?);
        let fresh = c["cached_windows"] == 0 && g["cached_windows"] == 0;
        results.push(json!({"capture":idx+1,"seconds":c["duration_s"],"cpu_wall_s":c["wall_s"],"cuda_requested_wall_s":g["wall_s"],"both_fresh":fresh,"selection_difference_s":delta,"same_review_edges":hints(g)==hints(c)}));
    }
    let report = json!({"build":14,"note":"CUDA requested for measurement only. Compare times only if both_fresh. Not an accuracy score or proof of GPU utilization. GPU pass runs first; disk caches may favor CPU.","pairs":results});
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(err)?
        .as_millis();
    let name = format!("Cutter-comparison-{nonce}.json");
    save(Path::new(&name), &report)?;
    println!(
        "{}\nReport: {name}",
        serde_json::to_string_pretty(&report).map_err(err)?
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_duration_different_cuts() {
        assert_eq!(diff(&[(2., 8.)], &[(4., 10.)]), 4.);
        assert_eq!(diff(&[(2., 4.), (4., 8.)], &[(2., 8.)]), 0.);
        assert!(
            ranges(&json!({"duration_s":90,"segments":[{"start":0,"end":3,"keep":true}]})).is_err()
        );
    }
}
