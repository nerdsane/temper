//! `as-production-reads <held> <fresh>`: whether a verdict record the suite holds and the one admission journals
//! now are the same record to production, which is what checks/85-suite-verdicts-are-admissions asks of them.
//!
//! Production reads a record through `VerdictRecord::read`, and then a node decides on it by
//! `temper_kernel::admitted::decide_load` and loads what `serving_verdict` gives, the API answers with its rules, its
//! steps not run and where it was refused, serve loads its modules, and a node's policy reads its sheet and what it
//! publishes. Because user app admission no longer runs `temper-seeds`, no field is left free: the two must read as
//! records, decide alike, serve the same IR, and match in every field (`held == fresh`). Exit 1 is a difference, and
//! exit 2 that this could not read what it reads.

use std::process::ExitCode;

use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{decide_load, serving_verdict};

/// What differs, to production, between the held record and the fresh one.
fn differences(held: &VerdictRecord, fresh: &VerdictRecord) -> Vec<String> {
    let mut found = Vec::new();
    let bundle = &fresh.key.bundle;
    let decides = |record: &VerdictRecord| decide_load(bundle, &THIS_RELEASE, core::slice::from_ref(record));
    if decides(held) != decides(fresh) {
        let (on_held, on_fresh) = (decides(held), decides(fresh));
        found.push(format!("a node decides {on_held:?} on the held record and {on_fresh:?} on admission's"));
    }
    let serves = |record: &VerdictRecord| {
        serving_verdict(bundle, &THIS_RELEASE, vec![record.clone()]).map(|served| served.stored)
    };
    if serves(held) != serves(fresh) {
        found.push("a node serves other IR from the held record than from admission's".to_string());
    }
    let fields: [(&str, bool); 11] = [
        ("key", held.key == fresh.key),
        ("refused-at", held.refused_at == fresh.refused_at),
        ("rule", held.rules == fresh.rules),
        ("log-position", held.log_positions == fresh.log_positions),
        ("compared-with", held.compared_with == fresh.compared_with),
        (
            "tool, trusted-base, not-yet-proven, kernel-fact, bound or step-not-run",
            held.basis == fresh.basis,
        ),
        ("sheet", held.sheet == fresh.sheet),
        ("published", held.published == fresh.published),
        ("stored", held.stored == fresh.stored),
        ("review-answer or review-refused", held.review == fresh.review),
        ("module", held.modules == fresh.modules),
    ];
    for (field, same) in fields {
        if !same {
            found.push(format!("its {field} lines differ"));
        }
    }
    if found.is_empty() && held != fresh {
        found.push("the two differ in a field this names none of".to_string());
    }
    found
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [held, fresh] = args.as_slice() else {
        eprintln!("usage: as-production-reads <held record> <admission's record>");
        return ExitCode::from(2);
    };
    let read = |path: &str| std::fs::read_to_string(path).map_err(|why| format!("{path}: {why}"));
    let (held_text, fresh_text) = match (read(held), read(fresh)) {
        (Ok(held), Ok(fresh)) => (held, fresh),
        (Err(why), _) | (_, Err(why)) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let Some(fresh_record) = VerdictRecord::read(&fresh_text) else {
        println!("admission's record {fresh} does not read as a record");
        return ExitCode::FAILURE;
    };
    let Some(held_record) = VerdictRecord::read(&held_text) else {
        println!("the held record {held} does not read as a record");
        return ExitCode::FAILURE;
    };
    let broken: Vec<String> = differences(&held_record, &fresh_record)
        .into_iter()
        .map(|why| format!("{held}: {why}"))
        .collect();
    for line in &broken {
        println!("{line}");
    }
    if broken.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
