//! `as-production-reads <root> <held> <fresh>`: whether a verdict record the suite holds and the one admission journals
//! now are the same record to production, which is what checks/85-suite-verdicts-are-admissions asks of them.
//!
//! Production reads a record through `VerdictRecord::read`, and then a node decides on it by
//! `temper_kernel::admitted::decide_load` and loads what `serving_verdict` gives, the API answers with its rules, its
//! steps not run and where it was refused, serve loads its modules, and a node's policy reads its sheet and what it
//! publishes. So the two must read as records, decide alike, serve the same IR, and be equal in every field but two kinds
//! of line no code outside admission reads, which are what admission's seed program writes of its own run:
//!
//! - the seed program's own line among the pinned tools (`tool seeds <version> <hash>`), whose hash is its build's, so it
//!   changes with every change to what it links (temper-sim and below);
//! - the bounds that say how each seed ran (`bound seeds: ...`): its traces, commits and the faults it landed;
//!
//! and, of the policy sheet, the rows that show those lines, exactly: the one of the record's own seed tool line
//! (`sheet | seeds <version> <hash> |`), the hash of the seed program's build, which every build of temper-sim and below
//! moves, and each one of a bound of how a seed ran (`sheet | seeds: ... |`), which every change to the seed schedule
//! moves. A held record keeps only what admission decides (Rita, 24 Nov 2026, check 85 option (b)): a change to how a
//! seed runs, its traces, commits, takeovers or the faults it landed, is the simulator's, not admission's, and fails no
//! held record. Every other sheet row is held.
//!
//! Every other field is held equal, read or not. That those two are unread is checked here by name, in the code of each
//! production crate (each under crates/ but admission's own two, temper-admission and temper-check, which write records,
//! and the harness, temper-sim and temper-scenarios), its comments left out: a file that names `pinned_tools` anywhere,
//! or `basis.bounds`, or that names `VerdictRecord`, `Basis` or a `.basis` and also names `bounds` at all, or that reads
//! a record's `.sheet`, fails this, but where `VerdictRecord` is declared, read and written, where its compared-with
//! lines alone are read (`compared_with_lines`, which keeps only lines that open with `COMPARED_WITH`), and the one
//! place a node hands the sheet over whole (`temper_kernel::policy`'s `sheet_for`), since then a line left free here
//! could change what production does. What this cannot see is a read by no name: the whole record or its basis compared by its derived
//! `PartialEq` or printed by its derived `Debug`, or a field reached by a macro. Exit 1 is a difference or such a read,
//! and exit 2 that this could not read what it reads.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{decide_load, serving_verdict};

/// The pinned tool whose line a seed program's build writes.
const SEED_TOOL: &str = "seeds";
/// How a bound that says how a seed ran begins.
const SEED_BOUND: &str = "seeds: ";
/// The crates that are no node's: admission's two, which write records, and the harness.
const NOT_READERS: [&str; 4] = ["temper-admission", "temper-check", "temper-sim", "temper-scenarios"];
/// The one file that may name the two fields, and the functions in it that may: the record's reader and its writer, and
/// the reader of its compared-with lines, which keeps only lines that open with `COMPARED_WITH`, never one of a seed, and
/// the reader of its vacuity lists, which keeps only lines that open with the vacuity step's own two openings, never one
/// of a seed.
const RECORD_FILE: &str = "crates/temper-ir/src/verdict_record.rs";
const RECORD_FNS: [&str; 4] = [
    "pub fn read(text: &str)",
    "pub fn text(&self)",
    "pub fn compared_with_lines<'a>(",
    "fn vacuity_lines<T>(",
];
/// The one place outside the record's own file that may read its sheet, which hands it over whole, as text.
const SHEET_READER: (&str, &str) = ("crates/temper-kernel/src/policy.rs", "pub fn sheet_for<'a>(");

/// A record as production reads it: all of it, less the two kinds of line only admission's seed program writes, and the
/// sheet's rows that show them: its seed program's build and each bound of how a seed ran.
fn as_read(record: &VerdictRecord) -> VerdictRecord {
    let mut read = record.clone();
    let builds = record
        .basis
        .pinned_tools
        .iter()
        .filter(|tool| tool.name == SEED_TOOL)
        .map(|tool| format!("| {} {} {} |", tool.name, tool.version, tool.sha256));
    let runs = record
        .basis
        .bounds
        .iter()
        .filter(|bound| bound.starts_with(SEED_BOUND))
        .map(|bound| format!("| {bound} |"));
    let shown: Vec<String> = builds.chain(runs).collect();
    read.basis.pinned_tools.retain(|tool| tool.name != SEED_TOOL);
    read.basis.bounds.retain(|bound| !bound.starts_with(SEED_BOUND));
    read.sheet.retain(|row| !shown.contains(row));
    read
}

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
    let (held, fresh) = (as_read(held), as_read(fresh));
    let fields: [(&str, bool); 11] = [
        ("key", held.key == fresh.key),
        ("refused-at", held.refused_at == fresh.refused_at),
        ("rule", held.rules == fresh.rules),
        ("log-position", held.log_positions == fresh.log_positions),
        ("compared-with", held.compared_with == fresh.compared_with),
        (
            "tool, trusted-base, not-yet-proven, kernel-fact, bound or step-not-run (the seed program's own lines left out)",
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

/// Each .rs file under a directory.
fn sources(dir: &Path, into: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            sources(&path, into)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            into.push(path);
        }
    }
    Ok(())
}

/// Where a function's body begins and ends in a text, by its braces, from the line that opens it.
fn span_of(text: &str, opening: &str) -> Option<(usize, usize)> {
    let start = text.find(opening)?;
    let open = start + text[start..].find('{')?;
    let mut depth = 0usize;
    for (at, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((start, open + at));
                }
            }
            _ => {}
        }
    }
    None
}

/// A line's code: the line up to a comment, if one starts on it.
fn code_of(line: &str) -> &str {
    line.find("//").map_or(line, |at| &line[..at])
}

/// Whether this code names this word as a whole identifier.
fn names(code: &str, word: &str) -> bool {
    code.match_indices(word).any(|(at, _)| {
        let before = code[..at].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        let after = code[at + word.len()..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        before && after
    })
}

/// Whether a file's code names a verdict record or its basis, so that a `bounds` in it may be the basis's.
fn names_a_record(text: &str) -> bool {
    text.lines().map(code_of).any(|code| {
        let squeezed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        names(code, "VerdictRecord") || names(code, "Basis") || squeezed.contains(".basis")
    })
}

/// Whether this line's code names one of the two fields with lines left free: the pinned tools by their field's name
/// anywhere, a basis's bounds by a field access, or, in a file that names a record, any `bounds`.
fn names_a_free_field(line: &str, in_a_record_file: bool) -> bool {
    let code = code_of(line);
    let squeezed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    names(code, "pinned_tools") || squeezed.contains("basis.bounds") || (in_a_record_file && names(code, "bounds"))
}

/// Whether this line's code reads a record's sheet by a field access (`.sheet`, not `.sheet_for`).
fn reads_a_sheet(line: &str) -> bool {
    let squeezed: String = code_of(line).chars().filter(|c| !c.is_whitespace()).collect();
    squeezed.match_indices(".sheet").any(|(at, word)| {
        squeezed[at + word.len()..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

/// Each place a production crate names a field left free, but in the record's own declaration, reader and writer.
fn reads_of_free_fields(root: &Path) -> std::io::Result<Vec<String>> {
    let mut found = Vec::new();
    for krate in std::fs::read_dir(root.join("crates"))? {
        let krate = krate?.path();
        let name = krate.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if NOT_READERS.contains(&name.as_str()) || !krate.join("src").is_dir() {
            continue;
        }
        let mut files = Vec::new();
        sources(&krate.join("src"), &mut files)?;
        files.sort();
        for file in files {
            let text = std::fs::read_to_string(&file)?;
            let relative = file.strip_prefix(root).unwrap_or(&file).to_string_lossy().into_owned();
            let allowed: Vec<(usize, usize)> = if relative == RECORD_FILE {
                RECORD_FNS.iter().filter_map(|opening| span_of(&text, opening)).collect()
            } else {
                Vec::new()
            };
            // The one function that hands a sheet over whole may read it, and nothing else free here.
            let sheet_allowed: Vec<(usize, usize)> = if relative == SHEET_READER.0 {
                span_of(&text, SHEET_READER.1).into_iter().chain(allowed.iter().copied()).collect()
            } else {
                allowed.clone()
            };
            let in_a_record_file = names_a_record(&text);
            let mut at = 0;
            for line in text.split_inclusive('\n') {
                let declared = relative == RECORD_FILE
                    && ["pub pinned_tools:", "pub bounds:"].iter().any(|field| line.trim_start().starts_with(field));
                let within = |spans: &[(usize, usize)]| spans.iter().any(|(start, end)| *start <= at && at <= *end);
                let named = names_a_free_field(line, in_a_record_file) && !declared && !within(&allowed);
                if named || (reads_a_sheet(line) && !within(&sheet_allowed)) {
                    found.push(format!("{relative}: {}", line.trim()));
                }
                at += line.len();
            }
        }
    }
    Ok(found)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [root, held, fresh] = args.as_slice() else {
        eprintln!("usage: as-production-reads <root> <held record> <admission's record>");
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
    let mut broken: Vec<String> = differences(&held_record, &fresh_record)
        .into_iter()
        .map(|why| format!("{held}: {why}"))
        .collect();
    match reads_of_free_fields(Path::new(root)) {
        Ok(reads) => broken.extend(reads.into_iter().map(|at| {
            format!(
                "a production crate names a field this leaves free, so its seed program's lines may change what \
                 production does: {at}"
            )
        })),
        Err(why) => {
            eprintln!("reading the production crates: {why}");
            return ExitCode::from(2);
        }
    }
    for line in &broken {
        println!("{line}");
    }
    if broken.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
