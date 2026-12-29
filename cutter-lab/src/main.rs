mod auto;
mod bench;
mod breaks;
mod compare;
mod context;
mod detect;
mod edges;
mod fusion;
mod learn;
mod picture;
mod program;
mod recovery;
mod render;
mod rescue;
use serde_json::{Value as V, json};
use std::{
    env,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
};
use tiny_http::{Header, Request, Response, Server};
type R<T> = Result<T, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}
struct Session {
    file: String,
    dir: PathBuf,
    d: f64,
    stamp: u64,
    state: Mutex<V>,
    origin: String,
    token: String,
    busy: Mutex<()>,
    preview: Mutex<()>,
    thumbnails: Mutex<()>,
    frames: Mutex<Vec<f64>>,
    draft_seq: Mutex<u64>,
}
fn stamp(p: &str) -> R<u64> {
    let m = fs::metadata(p).map_err(err)?;
    let mut h = DefaultHasher::new();
    (p, m.len(), m.modified().map_err(err)?).hash(&mut h);
    Ok(h.finish())
}
fn read(p: &Path) -> Option<V> {
    serde_json::from_reader(File::open(p).ok()?).ok()
}
fn save(p: &Path, v: &V) -> R<()> {
    let t = p.with_extension("tmp");
    let mut f = File::create(&t).map_err(err)?;
    write!(f, "{v}").map_err(err)?;
    f.sync_all().map_err(err)?;
    drop(f);
    fs::rename(t, p).map_err(err)
}
fn checked(v: &V, d: f64) -> R<Vec<(f64, f64)>> {
    let mut ranges = Vec::new();
    let mut prev = 0.;
    for r in v.as_array().ok_or("Expected list")? {
        let a = r["start"].as_f64().ok_or("Missing start")?;
        let b = r["end"].as_f64().ok_or("Missing end")?;
        if a < prev - 0.00001 || a < 0. || b <= a || b > d + 0.001 {
            return Err("Overlapping or invalid edit".into());
        }
        prev = b;
        if r["keep"].as_bool().ok_or("Missing selection")? {
            ranges.push((a, b))
        }
    }
    Ok(ranges)
}
fn check_bookends(rows: &mut Vec<V>, probe: impl Fn(f64, f64) -> Option<f64>) {
    for i in (1..rows.len()).rev() {
        if rows[i - 1]["reason"] != "program" || rows[i]["reason"] != "spot_cadence_review" {
            continue;
        }
        let g = rows[i]["group"].clone();
        let n = rows[i..]
            .iter()
            .take_while(|x| x["group"] == g && x["reason"] == "spot_cadence_review")
            .count();
        if n < 3 {
            continue;
        }
        let a = rows[i]["start"].as_f64().unwrap_or(0.);
        let b = rows[i + n - 1]["end"].as_f64().unwrap_or(0.);
        if b - a < 74.
            || a - rows[i - 1]["start"].as_f64().unwrap_or(a) < 31.
            || !rows[i..i + n].iter().all(|x| {
                let len = x["end"].as_f64().unwrap_or(0.) - x["start"].as_f64().unwrap_or(0.);
                [10., 15., 20., 30., 45., 60.]
                    .iter()
                    .any(|t| (len - t).abs() < 0.38)
            })
        {
            continue;
        }
        if let Some(start) = probe(a, b) {
            rows[i - 1]["end"] = json!(start);
            for r in &mut rows[i..i + n] {
                r["keep"] = json!(true);
                r["reason"] = json!("bookend_review");
            }
            rows.insert(
                i,
                json!({"start":start,"end":a,"group":g,"keep":true,"reason":"bookend_review"}),
            );
        }
    }
}
// A processing seam is not an edit. Restore only the portion of a complete
// cadence spot seen in one window that is inside the adjacent rejected row.
fn restore_seam(l: &mut V, r: &mut V, prev_end: f64, raw_start: f64) {
    let seam = r["start"].as_f64().unwrap();
    if l["end"] != r["start"]
        || l["keep"] == r["keep"]
        || l["confirmed"] == true
        || r["confirmed"] == true
        || l["teach"] == true
        || r["teach"] == true
    {
        return;
    }
    let a = l["start"].as_f64().unwrap();
    let b = r["end"].as_f64().unwrap();
    let t = if l["reason"] == "commercial_spot_cadence"
        && l["keep"] == true
        && prev_end > seam
        && prev_end <= b
        && prev_end - a <= 65.
    {
        prev_end
    } else if r["reason"] == "commercial_spot_cadence"
        && r["keep"] == true
        && raw_start < seam
        && raw_start > a
        && b - raw_start <= 65.
    {
        raw_start
    } else {
        return;
    };
    l["end"] = json!(t);
    r["start"] = json!(t);
}
#[test]
fn restores_only_real_crossings() {
    let mut a = json!({"start":0,"end":10.0,"keep":true,"reason":"commercial_spot_cadence"});
    let mut b = json!({"start":10.0,"end":30.0,"keep":false});
    restore_seam(&mut a, &mut b, 10., 10.);
    assert_eq!(a["end"], 10.);
    restore_seam(&mut a, &mut b, 30., 0.);
    assert_eq!(a["end"], 30.);
    assert_eq!(b["start"], b["end"]);
    let mut a = json!({"start":0,"end":20.0,"keep":false});
    let mut b = json!({"start":20.0,"end":40.0,"keep":true,"reason":"commercial_spot_cadence"});
    restore_seam(&mut a, &mut b, 50., 10.);
    assert_eq!(a["end"], 10.);
    assert_eq!(b["start"], 10.);
}
fn scan(s: &Session) -> R<()> {
    let mut carry = 0.;
    let mut start: f64 = 0.;
    let mut all: Vec<V> = vec![];
    let mut cues = vec![];
    let mut reused = 0;
    let timer = std::time::Instant::now();
    while start < s.d {
        let end = if start == 0. && s.d > 900. {
            120.
        } else {
            (start + 600.).min(s.d)
        };
        let left = (start - 75.).max(0.);
        let right = (end + 75.).min(s.d);
        let prefix = if env::var_os("CUTTER_NVDEC").is_some() {
            "nv-scan-v10"
        } else {
            "scan-v10"
        };
        let p = s.dir.join(format!("{prefix}-{start}.json"));
        let v = match read(&p) {
            Some(v) => {
                reused += 1;
                v
            }
            None => {
                let v: V = serde_json::from_str(&detect::scan(&s.file, left, right - left)?)
                    .map_err(err)?;
                if stamp(&s.file)? != s.stamp {
                    return Err("Source changed. Reopen to rescan.".into());
                }
                save(&p, &v)?;
                v
            }
        };
        let mut packet = v;
        if env::args().any(|v| v == "--scan") {
            println!("Measured through {:.0}%", 100. * end / s.d);
        }
        cues.push(json!([
            packet[1][0],
            packet[1][1],
            packet[1][2],
            packet[1][3],
            packet[1][4],
            packet[1][5]
        ]));
        let mut v = packet[0].take();
        if let Some(rows) = v.as_array_mut() {
            check_bookends(rows, |a, b| detect::bookends(&s.file, a, b));
            let plan = breaks::plan(rows, &packet[1])?;
            context::refine(rows, &packet[1])?;
            breaks::apply(rows, &plan);
        }
        let base = all
            .iter()
            .filter_map(|x| x["group"].as_u64())
            .max()
            .unwrap_or(0);
        for x in v.as_array().ok_or("Scanner returned invalid data")? {
            let mut r = x.clone();
            let a = r["start"].as_f64().ok_or("Missing start")?.max(start);
            let b = r["end"].as_f64().ok_or("Missing end")?.min(end);
            if b <= a {
                continue;
            }
            r["start"] = json!(a);
            r["end"] = json!(b);
            if a == start
                && let Some(last) = all.last_mut()
            {
                restore_seam(last, &mut r, carry, x["start"].as_f64().unwrap());
            }
            carry = x["end"].as_f64().unwrap();
            if r["start"] == r["end"] {
                continue;
            }
            if a == start
                && let Some(last) = all.last_mut()
                && last["keep"] == r["keep"]
                && last["reason"] == r["reason"]
                && last["end"] == r["start"]
                && x["start"].as_f64().unwrap() < start
            {
                last["end"] = json!(b);
                continue;
            }
            if let Some(g) = r["group"].as_u64().filter(|g| *g > 0) {
                r["group"] = json!(base + g)
            }
            all.push(r)
        }
        start = end;
        if end >= s.d {
            auto::plan(&mut all, &cues);
            fusion::refine(&mut all, &cues);
            {
                for row in &mut all {
                    if row["reason"] == "lead_in_review"
                        && row["alternative"].is_number()
                        && row["confirmed"] != true
                        && row["teach"] != true
                    {
                        row["keep"] = json!(false);
                    }
                }
            }
            recovery::refine(&mut all, &cues, s.d);
        }
        let evidence = if end >= s.d {
            Some(program::compare(&cues, &all, s.d))
        } else {
            None
        };
        if let Some(ref m) = evidence {
            save(&s.dir.join("evidence-v14.json"), m)?;
        }
        let mut state = s.state.lock().unwrap();
        if let Some(m) = evidence {
            state["dual"] = m;
        }
        state["progress"] = json!(start / s.d);
        state["segments"] = json!(all);
    }
    let state = s.state.lock().unwrap();
    if stamp(&s.file)? != s.stamp {
        return Err("Source changed during scan".into());
    }
    save(&s.dir.join("suggestions.json"), &state["segments"])?;
    bench::receipt(s, &all, &cues, reused, timer.elapsed().as_secs_f64())?;
    println!("Scan complete: {} segments", all.len());
    Ok(())
}
fn hdr(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}
fn header<'a>(r: &'a Request, k: &'static str) -> &'a str {
    r.headers()
        .iter()
        .find(|h| h.field.equiv(k))
        .map(|h| h.value.as_str())
        .unwrap_or("")
}
fn reply(r: Request, status: u16, mime: &str, data: impl Into<Vec<u8>>) {
    let _ = r.respond(
        Response::from_data(data)
            .with_status_code(status)
            .with_header(hdr("Content-Type", mime))
            .with_header(hdr("Cache-Control", "no-store"))
            .with_header(hdr("Referrer-Policy", "no-referrer"))
            .with_header(hdr("Cross-Origin-Resource-Policy", "same-origin"))
            .with_header(hdr("X-Frame-Options", "DENY")),
    );
}
fn video(r: Request, s: &Session) {
    let Ok(mut f) = File::open(&s.file) else {
        return reply(r, 404, "text/plain", "Source unavailable");
    };
    let n = f.metadata().map(|m| m.len()).unwrap_or(0);
    let range = header(&r, "Range")
        .strip_prefix("bytes=")
        .and_then(|x| x.split_once('-'));
    let (a, b) = match range {
        None => (0, n),
        Some(("", count)) => (n.saturating_sub(count.parse().unwrap_or(0)), n),
        Some((start, end)) => (
            start.parse().unwrap_or(n),
            end.parse::<u64>()
                .map(|t| t.saturating_add(1).min(n))
                .unwrap_or(n),
        ),
    };
    let b = if matches!(range, Some((_, ""))) {
        b.min(a.saturating_add(4 * 1024 * 1024))
    } else {
        b
    };
    if a >= b || f.seek(SeekFrom::Start(a)).is_err() {
        return reply(r, 416, "text/plain", "Invalid range");
    }
    let mime = match s.file.to_lowercase().rsplit('.').next() {
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        _ => "video/mp4",
    };
    let mut h = vec![
        hdr("Content-Type", mime),
        hdr("Accept-Ranges", "bytes"),
        hdr("Cross-Origin-Resource-Policy", "same-origin"),
        hdr("Cache-Control", "no-store"),
    ];
    let code = if range.is_some() {
        h.push(hdr("Content-Range", &format!("bytes {a}-{}/{n}", b - 1)));
        206
    } else {
        200
    };
    let _ = r.respond(Response::new(
        tiny_http::StatusCode(code),
        h,
        std::io::BufReader::with_capacity(256 * 1024, f.take(b - a)),
        Some((b - a) as usize),
        None,
    ));
}
fn post(r: &mut Request, s: &Session, export: bool) -> R<String> {
    let _guard = s
        .busy
        .try_lock()
        .map_err(|_| "Save or export in progress")?;
    let v: V = serde_json::from_reader(r.as_reader().take(8_388_608)).map_err(err)?;
    let ranges = checked(&v, s.d)?;
    if stamp(&s.file)? != s.stamp {
        return Err("Source has changed; reopen the project".into());
    }
    if export {
        if ranges.is_empty() {
            return Err("Select at least one clip".into());
        }
        let mut runs: Vec<(f64, f64)> = Vec::new();
        for (a, b) in ranges {
            if let Some(last) = runs.last_mut()
                && (last.1 - a).abs() < 0.00001
            {
                last.1 = b;
            } else {
                runs.push((a, b))
            }
        }
        render::export(&s.file, &s.dir, &runs)
    } else {
        learn::prepare(s, &v)?;
        save(&s.dir.join("edit.json"), &v)?;
        s.state.lock().unwrap()["saved"] = v;
        Ok("Saved".into())
    }
}
fn handle(mut r: Request, s: &Session) {
    let text = "text/plain; charset=utf-8";
    let url = r.url().to_string();
    let route = url.strip_prefix(&s.token).unwrap_or("invalid");
    if header(&r, "Host") != s.origin.trim_start_matches("http://") {
        return reply(r, 403, text, "Forbidden");
    }
    match (r.method().as_str(), route) {
        ("GET", "/") => reply(
            r,
            200,
            "text/html; charset=utf-8",
            include_str!("../index.html"),
        ),
        ("GET", "/state") => reply(
            r,
            200,
            "application/json",
            s.state.lock().unwrap().to_string(),
        ),
        ("GET" | "HEAD", "/video") => video(r, s),
        ("GET", x) if x.starts_with("/thumb?at=") || x.starts_with("/frame?at=") => {
            let thumb = x.starts_with("/thumb");
            match edges::get(s, &x[10..], thumb) {
                Ok(data) => reply(
                    r,
                    200,
                    if thumb {
                        "image/jpeg"
                    } else {
                        "application/json"
                    },
                    data,
                ),
                Err(e) => reply(r, 400, text, e),
            }
        }
        ("GET", x) if x.starts_with("/clip?t=") => {
            let Ok(_g) = s.preview.lock() else {
                return reply(r, 503, text, "Unavailable");
            };
            let t = x[8..]
                .split('&')
                .next()
                .and_then(|x| x.parse::<f64>().ok())
                .unwrap_or(-1.);
            if !(0.0..s.d).contains(&t) {
                return reply(r, 400, text, "Invalid time");
            }
            match render::clip(&s.file, t) {
                Ok(bytes) => reply(r, 200, "video/mp4", bytes),
                Err(e) => reply(r, 500, text, e),
            }
        }
        ("POST", "/draft") if header(&r, "Origin") == s.origin => {
            let result = (|| -> R<()> {
                let v: V = serde_json::from_reader(r.as_reader().take(8388608)).map_err(err)?;
                let n = v["seq"].as_u64().ok_or("Missing revision")?;
                let mut seq = s.draft_seq.lock().unwrap();
                if n <= *seq {
                    return Ok(());
                }
                if !v["rows"].is_null() {
                    checked(&v["rows"], s.d)?;
                }
                save(&s.dir.join("draft.json"), &v)?;
                *seq = n;
                s.state.lock().unwrap()["draft"] = v;
                Ok(())
            })();
            match result {
                Ok(()) => reply(r, 200, text, "Saved"),
                Err(e) => reply(r, 400, text, e),
            }
        }
        ("POST", "/preferences") if header(&r, "Origin") == s.origin => {
            let result = (|| -> R<()> {
                let _g = s.busy.try_lock().map_err(|_| "Another save in progress")?;
                let v: V = serde_json::from_reader(r.as_reader().take(4194304)).map_err(err)?;
                if !v.is_object() {
                    return Err("Expected preferences object".into());
                }
                save(&s.dir.parent().unwrap().join("preferences.json"), &v)?;
                s.state.lock().unwrap()["preferences"] = v;
                Ok(())
            })();
            match result {
                Ok(()) => reply(r, 200, text, "Saved"),
                Err(e) => reply(r, 400, text, e),
            }
        }
        ("POST", "/discover") if header(&r, "Origin") == s.origin => match learn::discover(s) {
            Ok(v) => reply(r, 200, "application/json", v),
            Err(e) => reply(r, 400, text, e),
        },
        ("POST", "/matches") if header(&r, "Origin") == s.origin => match learn::find(s) {
            Ok(v) => reply(r, 200, "application/json", v),
            Err(e) => reply(r, 400, text, e),
        },
        ("POST", "/save" | "/export") if header(&r, "Origin") == s.origin => {
            match post(&mut r, s, route == "/export") {
                Ok(out) => reply(r, 200, text, out),
                Err(e) => reply(r, 400, text, e),
            }
        }
        _ => reply(r, 404, text, "Not found"),
    }
}
fn main() -> R<()> {
    let args: Vec<_> = env::args().collect();
    if args.get(1).is_some_and(|a| a == "--compare") {
        return compare::run(&args[2..]);
    }
    if args.get(1).is_some_and(|x| x == "--batch") {
        return bench::batch(&args[2..]);
    }
    if args.get(1).is_some_and(|x| x == "--benchmark") {
        return bench::run();
    }
    let file = fs::canonicalize(
        args.get(1)
            .ok_or("Usage: cutter-lab VIDEO [--scan | --no-open]")?,
    )
    .map_err(err)?
    .to_str()
    .ok_or("Invalid path")?
    .to_owned();
    let id = stamp(&file)?;
    let dir = env::current_dir()
        .map_err(err)?
        .join(format!("CutterProjects/{id:016x}"));
    fs::create_dir_all(&dir).map_err(err)?;
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_format",
            "-show_streams",
            "-of",
            "json",
            &file,
        ])
        .output()
        .map_err(err)?;
    if !probe.status.success() {
        return Err(String::from_utf8_lossy(&probe.stderr).into_owned());
    }
    let meta: V = serde_json::from_slice(&probe.stdout).map_err(err)?;
    let d = meta["format"]["duration"]
        .as_str()
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|x| *x > 0. && x.is_finite())
        .ok_or("Missing duration")?;
    let video = meta["streams"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["codec_type"] == "video"))
        .ok_or("No video")?;
    let fps = video["avg_frame_rate"]
        .as_str()
        .and_then(|x| x.split_once('/'))
        .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
        .filter(|x| *x > 0. && x.is_finite())
        .unwrap_or(30.);
    println!("Project: {}", dir.display());
    let state = json!({"draft":read(&dir.join("draft.json")),"projectId":format!("{id:016x}"),"preferences":read(&dir.parent().unwrap().join("preferences.json")).unwrap_or(json!({})),"duration":d,"fps":fps,"name":Path::new(&file).file_name().unwrap().to_string_lossy(),"progress":0,"error":"","segments":[],"saved":read(&dir.join("edit.json"))});
    let offline = args.iter().any(|x| x == "--scan");
    let mut s = Session {
        file,
        dir,
        d,
        stamp: id,
        state: Mutex::new(state),
        busy: Mutex::new(()),
        preview: Mutex::new(()),
        thumbnails: Mutex::new(()),
        frames: Mutex::new(Vec::new()),
        draft_seq: Mutex::new(0),
        origin: String::new(),
        token: String::new(),
    };
    if args.iter().any(|x| x == "--index-audio") {
        let v = learn::envelope(&s)?;
        println!("{} bins", v.len());
        return Ok(());
    }
    if args.iter().any(|x| x == "--discover") {
        println!("{}", learn::discover(&s)?);
        return Ok(());
    }
    if offline {
        return scan(&s);
    }
    let server = Arc::new(Server::http("127.0.0.1:0").map_err(err)?);
    s.origin = format!("http://{}", server.server_addr());
    let mut token = [0u8; 16];
    getrandom::fill(&mut token).map_err(err)?;
    s.token = format!("/{:032x}", u128::from_be_bytes(token));
    let url = format!("{}{}/", s.origin, s.token);
    println!("{url}");
    let s = Arc::new(s);
    let w = s.clone();
    thread::spawn(move || {
        if let Err(e) = scan(&w) {
            eprintln!("{e}");
            w.state.lock().unwrap()["error"] = json!(e)
        }
    });
    if !args.iter().any(|x| x == "--no-open") {
        #[cfg(windows)]
        let _ = Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn();
        #[cfg(not(windows))]
        let _ = Command::new("xdg-open").arg(&url).spawn();
    }
    for _ in 0..7 {
        let server = server.clone();
        let s = s.clone();
        thread::spawn(move || {
            for r in server.incoming_requests() {
                handle(r, &s)
            }
        });
    }
    for r in server.incoming_requests() {
        handle(r, &s)
    }
    Ok(())
}
#[test]
fn rejects_overlap() {
    assert!(
        checked(
            &json!([{"start":0,"end":5,"keep":true},{"start":4,"end":6,"keep":false}]),
            7.
        )
        .is_err()
    );
}
