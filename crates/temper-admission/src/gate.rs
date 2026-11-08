//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. A step that can't run counts
//! as failed, so until a step's unit lands the gate admits nothing it can't check. Each step that lands
//! takes its place here. The verdict's basis names every step not run.

use temper_check::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use temper_check::checker::hash::sha256;
use temper_ir::encoding::bytes_to_ir_bytes;
use temper_ir::verdict_record::{Basis, PinnedTool, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord};

/// Every step, as S-VERIFY-01 lists them.
const STEPS: &[&str] = &[
    "parse and type-check into canonical IR",
    "a verdict for every rule",
    "the evolution check against stored records",
    "the modules the spec names, each proved and built from its own source",
    "module review",
    "the vacuity and seed checks",
];

/// The refusal while the one loader has not landed, which every later step reads from.
const NO_LOADER: &str = "parse and type-check into canonical IR: the loader has not landed, so this step can't run";
/// A bundle whose spec is not text is refused by what reads it, whatever that comes to.
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";

/// A bundle's content hash, in hex. It is taken over the IR's canonical form, which starts with the
/// encoding's version, so the version, and the Temper library it versions, is inside the hash.
pub fn bundle_hash(bundle: &[u8]) -> String {
    sha256(bytes_to_ir_bytes(bundle).as_slice()).hex()
}

/// What the steps made of these bytes.
struct Judged {
    refused_at: &'static str,
    rules: Vec<RuleVerdict>,
    steps_not_run: Vec<String>,
}

fn judge(bundle: &[u8]) -> Judged {
    let refused_at = match core::str::from_utf8(bundle) {
        Ok(_) => NO_LOADER,
        Err(_) => NOT_TEXT,
    };
    Judged {
        refused_at,
        rules: Vec::new(),
        steps_not_run: STEPS.iter().map(ToString::to_string).collect(),
    }
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools. Nothing here reads a clock,
/// a variable or the machine, so anyone holding those gets this record, byte for byte (S-VERIFY-07).
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let judged = judge(bundle);
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
    VerdictRecord {
        key: VerdictKey {
            bundle: bundle_hash(bundle),
            versions: THIS_RELEASE,
        },
        refused_at: Some(judged.refused_at.to_string()),
        rules: judged.rules,
        log_positions: Vec::new(),
        basis: Basis {
            pinned_tools,
            trusted_base: list(&TRUSTED_BASE),
            not_yet_proven: list(&NOT_YET_PROVEN),
            kernel_facts: Vec::new(),
            bounds: Vec::new(),
            steps_not_run: judged.steps_not_run,
        },
    }
}
