//! results <first UTC time> [--skip=TEXT ...]: builds RESULTS.md from RESULTS.in.md, putting in
//! place of the line {{TABLE}} one row per result of each run that runs.log holds from that time
//! on, except runs whose command contains a --skip text. Run from the model's directory.

use std::collections::BTreeMap;

/// Each property's witnesses (protocol section 6), as props.rs names them.
fn wits(p: &str) -> &'static [&'static str] {
    match p {
        "SC-1a" | "SC-1b" | "SC-2" | "S-4" => &["W-SC1"],
        "SC-3" | "S-2a" | "S-2c" => &["W-SC3"],
        "SC-5b" => &["W-SC5"],
        "LS-1" => &["W-LS1"],
        "E-1" | "E-2" => &["W-E1"],
        "E-3" => &["W-E3"],
        "E-4" => &["W-E4"],
        "E-5" => &["W-E5"],
        "E-6" => &["W-E6"],
        "X-1" => &["W-X1"],
        "X-2" => &["W-X2"],
        "H-1a" => &["W-H1a"],
        "L-5" => &["W-L5", "W-L5b"],
        "H-1b" => &["W-H1b"],
        _ => &[],
    }
}

fn arg<'a>(args: &'a [&'a str], key: &str) -> Option<&'a str> {
    args.iter().find_map(|a| a.strip_prefix(key))
}

fn row(line: &str) -> Vec<String> {
    let f: Vec<&str> = line.split(" | ").map(str::trim).collect();
    if f.len() < 6 || f[2].contains("no result") {
        return vec![];
    }
    let args: Vec<&str> = f[1].split_whitespace().collect();
    let mut sets = vec![];
    for (i, a) in args.iter().enumerate() {
        if *a == "--set" { if let Some(v) = args.get(i + 1) { sets.push(*v) } }
        if let Some(v) = a.strip_prefix("--set=") { sets.push(v) }
    }
    let is_choice = |s: &str| ["OUTSIDE_CALL=", "CALL_UNKNOWN=", "TAKEOVER="].iter().any(|c| s.starts_with(c));
    let design = sets.iter().find_map(|s| s.strip_prefix("LOG_DESIGN=")).unwrap_or("PerNodeLogSealed");
    let switched: Vec<&str> = sets.iter().copied().filter(|s| is_choice(s)).collect();
    let consts: Vec<&str> = sets.iter().copied().filter(|s| !is_choice(s) && !s.starts_with("LOG_DESIGN=")).collect();
    let size = arg(&args, "--size=").unwrap_or("?").to_string() + &consts.iter().map(|c| format!(" + {c}")).collect::<String>();
    let mode = arg(&args, "--mode=").unwrap_or("bfs");
    let check = arg(&args, "--check=").unwrap_or("safety");
    let sym = if args.contains(&"--sym") { ", symmetry" } else { "" };
    let how = match (check, mode) {
        ("fair", _) => "liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive)".to_string(),
        (_, "sim") => format!("{}simulation, {} walks of at most {} states, seed {}", if check == "quiescence" { "liveness as quiescence, " } else { "" },
            arg(&args, "--runs=").unwrap_or("10000"), arg(&args, "--depth=").unwrap_or("200"), arg(&args, "--seed=").unwrap_or("1")),
        (_, "shortest") => "shortest failing run (BFS, one thread); witnesses not evaluated".to_string(),
        (c, m) => format!("{}{}{sym}, exhaustive", if c == "quiescence" { "liveness as quiescence, " } else { "" }, m.to_uppercase()),
    };
    let kv: BTreeMap<&str, &str> = f[2].split_whitespace().filter_map(|x| x.split_once('=')).collect();
    let mut groups: Vec<(&str, Vec<&str>)> = vec![];
    for (p, r) in &kv {
        if p.starts_with("W-") || p.starts_with("Z-") { continue; }
        match groups.iter_mut().find(|g| g.0 == *r) { Some(g) => g.1.push(p), None => groups.push((r, vec![p])) }
    }
    let order = |p: &str| ["SC-", "S-", "LS-", "E-", "X-", "H-", "L-"].iter().position(|x| p.starts_with(x)).unwrap_or(9);
    groups.iter_mut().for_each(|g| g.1.sort_by_key(|p| (order(p), p.to_string())));
    groups.into_iter().map(|(r, ps)| {
        let mut w: Vec<&str> = vec![];
        ps.iter().flat_map(|p| wits(p).iter()).for_each(|x| if !w.contains(x) { w.push(x) });
        let (got, miss): (Vec<&str>, Vec<&str>) = w.iter().partition(|x| kv.get(*x) == Some(&"reached"));
        let wtxt = if mode == "shortest" { "not evaluated".to_string() } else {
            [(got, "reached"), (miss, "not reached")].iter().filter(|x| !x.0.is_empty()).map(|x| format!("{} {}", x.0.join(", "), x.1)).collect::<Vec<_>>().join("; ")
        };
        let result = match r {
            "checked" => "checked".to_string(),
            "vacuous" => "vacuous".to_string(),
            "incomplete" => "no failure found; incomplete".to_string(),
            x if x.starts_with("FAILS-in-") => format!("**FAILS**, shortest run {} steps", x.trim_start_matches("FAILS-in-").trim_end_matches("-steps")),
            "FAILS" => "**FAILS**".to_string(),
            x => x.to_string(),
        };
        format!("| {} | `{size}` | {design} | {} | {how} | {result} | {} | {} | {} |", ps.join(", "),
            if switched.is_empty() { "none".to_string() } else { switched.join(", ") }, if wtxt.is_empty() { "none in section 6".into() } else { wtxt },
            f[3].trim_start_matches("states "), f[4].trim_end_matches(" s"))
    }).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().expect("usage: results <first UTC time> [--skip=TEXT ...]").clone();
    let skip: Vec<&str> = args.iter().filter_map(|a| a.strip_prefix("--skip=")).collect();
    let log = std::fs::read_to_string("runs.log").expect("runs.log");
    let mut table = vec![
        "| Properties | Size | LOG_DESIGN | Switched | Check | Result | Witnesses | States | Seconds |".to_string(),
        "|---|---|---|---|---|---|---|---|---|".to_string(),
    ];
    for line in log.lines().filter(|l| l.get(..20).is_some_and(|t| t >= first.as_str()) && !skip.iter().any(|s| l.contains(s))) {
        table.extend(row(line));
    }
    let doc = std::fs::read_to_string("RESULTS.in.md").expect("RESULTS.in.md").replace("{{TABLE}}", &table.join("\n"));
    std::fs::write("RESULTS.md", &doc).expect("RESULTS.md");
    println!("RESULTS.md: {} lines, {} rows", doc.lines().count(), table.len() - 2);
}
