//! The verdict store (C-15): `<store>/<bundle hash>/<versions>.verdict`, one record per key, each written
//! whole. Only this file writes a record, and what serves links none of this crate.

use temper_io::{IoFailure, make_directories, write_durably};
use temper_ir::verdict_record::VerdictRecord;

/// Why a verdict was not journaled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalFailure {
    Io(IoFailure),
    /// A value would break a record's one-line-per-value form.
    NotOneLine {
        value: String,
    },
    /// An actor's name would break a log position's `<actor> <position>` form.
    NotOneWord {
        value: String,
    },
}

impl From<IoFailure> for JournalFailure {
    fn from(failure: IoFailure) -> Self {
        JournalFailure::Io(failure)
    }
}

/// `<word> <value>` as one line of a record, which has no way to hold a newline.
fn line(text: &mut String, word: &str, value: &str) -> Result<(), JournalFailure> {
    if value.contains('\n') {
        return Err(JournalFailure::NotOneLine {
            value: value.to_string(),
        });
    }
    text.push_str(word);
    text.push(' ');
    text.push_str(value);
    text.push('\n');
    Ok(())
}

/// A record's text. Its fields' order is fixed, and it holds nothing but them, so one record has one text.
pub fn record_text(record: &VerdictRecord) -> Result<String, JournalFailure> {
    let mut text = String::from("temper-verdict\n");
    let versions = &record.key.versions;
    line(&mut text, "bundle", &record.key.bundle)?;
    line(&mut text, "kernel", &versions.kernel.to_string())?;
    line(&mut text, "verifier", &versions.verifier.to_string())?;
    line(&mut text, "proof-checker", &versions.proof_checker.to_string())?;
    line(&mut text, "reviewer", &versions.reviewer.to_string())?;
    line(&mut text, "budget", &versions.calibration.to_string())?;
    if let Some(step) = &record.refused_at {
        line(&mut text, "refused-at", step)?;
    }
    for rule in &record.rules {
        line(&mut text, "rule", &format!("{} {}", rule.rule, rule.outcome.word()))?;
    }
    for read in &record.log_positions {
        if read.actor.contains(' ') {
            return Err(JournalFailure::NotOneWord {
                value: read.actor.clone(),
            });
        }
        line(&mut text, "log-position", &format!("{} {}", read.actor, read.position))?;
    }
    let basis = &record.basis;
    for tool in &basis.pinned_tools {
        line(
            &mut text,
            "tool",
            &format!("{} {} {}", tool.name, tool.version, tool.sha256),
        )?;
    }
    let lists = [
        ("trusted-base", &basis.trusted_base),
        ("not-yet-proven", &basis.not_yet_proven),
        ("kernel-fact", &basis.kernel_facts),
        ("bound", &basis.bounds),
        ("step-not-run", &basis.steps_not_run),
        ("sheet", &record.sheet),
        ("published", &record.published),
    ];
    for (word, values) in lists {
        for value in values {
            line(&mut text, word, value)?;
        }
    }
    text.push_str("end\n");
    Ok(text)
}

/// Journals a verdict under its key and says where. The same key again replaces what is there: admission
/// on the same inputs writes the same bytes.
pub fn journal(store: &str, record: &VerdictRecord) -> Result<String, JournalFailure> {
    let text = record_text(record)?;
    let directory = format!("{store}/{}", record.key.bundle);
    make_directories(&directory)?;
    let path = format!("{directory}/{}", record.key.file_name());
    write_durably(&path, &text)?;
    Ok(path)
}
