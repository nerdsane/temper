//! The install gate's steps, in order (S-VERIFY-01), and the bundle's hash. A step that can't run counts
//! as failed, so until a step's unit lands the gate admits nothing it can't check. Each step that lands
//! takes its place here. The verdict's basis names every step not run.

use temper_check::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use temper_check::checker::hash::sha256;
use temper_check::loader::{Admitted, BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::encoding::to_ir_bytes;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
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

/// The refusal while the rules' verdicts have not landed, which every later step reads from.
const NO_RULE_VERDICT: &str = "a verdict for every rule: the verifier has not landed, so this step can't run";
/// A bundle whose spec is not text is refused by what reads it, whatever that comes to.
const NOT_TEXT: &str = "parse and type-check into canonical IR: the spec is not UTF-8";
/// A bundle the one loader refused, with what it refused it for.
const REFUSED_BY_THE_LOADER: &str = "parse and type-check into canonical IR";
/// What a bundle file is to the one loader: one spec, with no module source until module review lands.
const THE_SPEC: &str = "spec.qnt";

/// The bytes' own hash, for a bundle the loader refused and so has no canonical bytes. It is taken over the
/// IR's canonical form, which starts with the encoding's version.
pub fn bundle_hash(bundle: &[u8]) -> String {
    sha256(to_ir_bytes(&bundle.to_vec()).as_slice()).hex()
}

/// These bytes through the one loader, which turns a skin into IR and runs only here and in the gate.
fn load_bytes(bundle: &str) -> Result<Admitted, LoadRefusal> {
    let files = [BundleFile {
        path: THE_SPEC.to_string(),
        text: bundle.to_string(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
}

/// What the steps made of these bytes.
struct Judged {
    /// The hash a verdict names: the kernel's over the bundle's canonical bytes, once the loader took it.
    hash: String,
    refused_at: String,
    rules: Vec<RuleVerdict>,
    steps_not_run: Vec<String>,
}

fn judge(bundle: &[u8]) -> Judged {
    let (hash, refused_at, steps_run) = match core::str::from_utf8(bundle).map(load_bytes) {
        Ok(Ok(admitted)) => (admitted.hash.hex(), NO_RULE_VERDICT.to_string(), 1),
        Ok(Err(refusal)) => (
            bundle_hash(bundle),
            format!("{REFUSED_BY_THE_LOADER}: {refusal:?}"),
            0,
        ),
        Err(_) => (bundle_hash(bundle), NOT_TEXT.to_string(), 0),
    };
    Judged {
        hash,
        refused_at,
        rules: Vec::new(),
        steps_not_run: STEPS.iter().skip(steps_run).map(ToString::to_string).collect(),
    }
}

/// The verdict on a bundle, from nothing but its bytes and the pinned tools. Nothing here reads a clock,
/// a variable or the machine, so anyone holding those gets this record, byte for byte (S-VERIFY-07).
pub fn verdict_on(bundle: &[u8], pinned_tools: Vec<PinnedTool>) -> VerdictRecord {
    let judged = judge(bundle);
    let list = |lines: &[&str]| lines.iter().map(ToString::to_string).collect();
    VerdictRecord {
        key: VerdictKey {
            bundle: judged.hash,
            versions: THIS_RELEASE,
        },
        refused_at: Some(judged.refused_at),
        rules: judged.rules,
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
