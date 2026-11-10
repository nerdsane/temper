//! results <first UTC time> [--skip=TEXT ...]: builds RESULTS.md from RESULTS.in.md, putting in
//! place of the line {{TABLE}} one row per result of each run that runs.log holds from that time
//! on, except runs whose command contains a --skip text. Run from the model's directory.

use std::collections::BTreeMap;

/// Each property's witnesses (protocol section 6), as properties.rs names them.
fn witnesses_of(property: &str) -> &'static [&'static str] {
    match property {
        "SC-1a" | "SC-1b" | "SC-2" | "S-4" => &["W-SC1"],
        "SC-3" | "S-2a" | "S-2c" => &["W-SC3"],
        "SC-5b" => &["W-SC5"],
        "LS-1" => &["W-LS1"],
        "E-1" | "E-2" => &["W-E1"],
        "E-3" => &["W-E3"],
        "E-4" => &["W-E4"],
        "E-5" => &["W-E5"],
        "E-6" => &["W-E6"],
        "D29-1" | "D29-2a" | "D29-2b" | "D29-3" => &["W-E1"],
        "D29-2c" => &["W-X2"],
        "D29-4" => &["W-RUN-PAGES", "W-RUN-FAILS"],
        "D29-5" => &["W-RUN-REPLAY"],
        "X-1" => &["W-X1"],
        "X-3" => &["W-E3"],
        "H-1a" => &["W-H1a"],
        "L-5" => &["W-L5", "W-L5b"],
        "H-1b" => &["W-H1b"],
        _ => &[],
    }
}

fn option_value<'a>(args: &'a [&'a str], prefix: &str) -> Option<&'a str> {
    args.iter().find_map(|arg| arg.strip_prefix(prefix))
}

/// One runs.log line as table rows: one row per result it reports.
fn rows_of_log_line(line: &str) -> Vec<String> {
    let fields: Vec<&str> = line.split(" | ").map(str::trim).collect();
    if fields.len() < 6 || fields[2].contains("no result") {
        return vec![];
    }
    let args: Vec<&str> = fields[1].split_whitespace().collect();
    let mut set_options = vec![];
    for (index, arg) in args.iter().enumerate() {
        if *arg == "--set" { if let Some(value) = args.get(index + 1) { set_options.push(*value) } }
        if let Some(value) = arg.strip_prefix("--set=") { set_options.push(value) }
    }
    let is_named_choice = |option: &str| ["OUTSIDE_CALL=", "CALL_UNKNOWN=", "TAKEOVER="].iter().any(|choice| option.starts_with(choice));
    let size_name = option_value(&args, "--size=").unwrap_or("reply-d");
    let design = if size_name.starts_with("reply-") { "none" } else { set_options.iter().find_map(|option| option.strip_prefix("LOG_DESIGN=")).unwrap_or("PerNodeLogSealed") };
    let switched: Vec<&str> = set_options.iter().copied().filter(|option| is_named_choice(option)).collect();
    let constants: Vec<&str> = set_options.iter().copied().filter(|option| !is_named_choice(option) && !option.starts_with("LOG_DESIGN=")).collect();
    let size = size_name.to_string() + &constants.iter().map(|constant| format!(" + {constant}")).collect::<String>();
    let mode = option_value(&args, "--mode=").unwrap_or("bfs");
    let check = option_value(&args, "--check=").unwrap_or("safety");
    let symmetry = if args.contains(&"--sym") { ", symmetry" } else { "" };
    let how = match (check, mode) {
        ("fair", _) => "liveness under A-1, A-2, A-3 (fair-cycle search, exhaustive)".to_string(),
        (_, "sim") => format!("{}simulation, {} walks of at most {} states, seed {}", if check == "quiescence" { "liveness as quiescence, " } else { "" },
            option_value(&args, "--runs=").unwrap_or("10000"), option_value(&args, "--depth=").unwrap_or("200"), option_value(&args, "--seed=").unwrap_or("1")),
        (_, "shortest") => "shortest run (BFS, one thread); witnesses not evaluated".to_string(),
        (check, mode) => format!("{}{}{symmetry}, exhaustive", match check { "quiescence" => "liveness as quiescence, ", "all" => "safety and liveness as quiescence, ", _ => "" }, mode.to_uppercase()),
    };
    let result_of_id: BTreeMap<&str, &str> = fields[2].split_whitespace().filter_map(|pair| pair.split_once('=')).collect();
    let mut properties_by_result: Vec<(&str, Vec<&str>)> = vec![];
    let is_witness = |id: &str| id.starts_with("W-") || id.starts_with("Z-");
    for (id, result) in &result_of_id {
        if is_witness(id) && !result.starts_with("REACHED-in-") && *result != "not-reached" || (is_witness(id) && mode != "shortest") { continue; }
        match properties_by_result.iter_mut().find(|group| group.0 == *result) {
            Some(group) => group.1.push(id),
            None => properties_by_result.push((result, vec![id])),
        }
    }
    let table_order = |id: &str| ["SC-", "S-", "LS-", "E-", "D29-", "X-", "H-", "L-"].iter().position(|prefix| id.starts_with(prefix)).unwrap_or(9);
    properties_by_result.iter_mut().for_each(|group| group.1.sort_by_key(|id| (table_order(id), id.to_string())));
    properties_by_result.into_iter().map(|(result, properties)| {
        let mut witnesses: Vec<&str> = vec![];
        properties.iter().flat_map(|property| witnesses_of(property).iter()).for_each(|witness| if !witnesses.contains(witness) { witnesses.push(witness) });
        let (reached, not_reached): (Vec<&str>, Vec<&str>) = witnesses.iter().partition(|witness| result_of_id.get(*witness) == Some(&"reached"));
        let witness_text = if mode == "shortest" { "not evaluated".to_string() } else {
            [(reached, "reached"), (not_reached, "not reached")].iter().filter(|group| !group.0.is_empty()).map(|group| format!("{} {}", group.0.join(", "), group.1)).collect::<Vec<_>>().join("; ")
        };
        let result_text = match result {
            "checked" => "checked".to_string(),
            "vacuous" => "vacuous".to_string(),
            "incomplete" => "no failure found; incomplete".to_string(),
            shortest if shortest.starts_with("FAILS-in-") => format!("**FAILS**, shortest run {} steps", shortest.trim_start_matches("FAILS-in-").trim_end_matches("-steps")),
            shortest if shortest.starts_with("REACHED-in-") => format!("reached, shortest run {} steps", shortest.trim_start_matches("REACHED-in-").trim_end_matches("-steps")),
            "FAILS" => "**FAILS**".to_string(),
            other => other.to_string(),
        };
        format!("| {} | `{size}` | {design} | {} | {how} | {result_text} | {} | {} | {} |", properties.join(", "),
            if switched.is_empty() { "none".to_string() } else { switched.join(", ") }, if witness_text.is_empty() { "none in section 6".into() } else { witness_text },
            fields[3].trim_start_matches("states "), fields[4].trim_end_matches(" s"))
    }).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first_time = args.first().expect("usage: results <first UTC time> [--skip=TEXT ...]").clone();
    let skip_texts: Vec<&str> = args.iter().filter_map(|arg| arg.strip_prefix("--skip=")).collect();
    let log = std::fs::read_to_string("runs.log").expect("runs.log");
    let mut table = vec![
        "| Properties | Size | LOG_DESIGN | Switched | Check | Result | Witnesses | States | Seconds |".to_string(),
        "|---|---|---|---|---|---|---|---|---|".to_string(),
    ];
    let lines_wanted = log.lines().filter(|line| {
        line.get(..20).is_some_and(|time| time >= first_time.as_str()) && !skip_texts.iter().any(|text| line.contains(text))
    });
    for line in lines_wanted {
        table.extend(rows_of_log_line(line));
    }
    let doc = std::fs::read_to_string("RESULTS.in.md").expect("RESULTS.in.md").replace("{{TABLE}}", &table.join("\n"));
    std::fs::write("RESULTS.md", &doc).expect("RESULTS.md");
    println!("RESULTS.md: {} lines, {} rows", doc.lines().count(), table.len() - 2);
}
