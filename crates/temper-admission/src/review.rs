//! The stand-in reviewer (S-VERIFY-08's default, Sesh's decision 115): for temper-v2's own sample modules only, and named
//! as a stand-in in every verdict that holds its answer. It passes a module whose source is one of those samples, word for
//! word, and gives no answer on anything else, so every other module is refused with the reviewer's silence, which is never
//! stored, and an actual reviewer slots in at the same seam later and is asked afresh.
//!
//! On an operator's own machine it may also be handed a list of sources by their hashes, from a file outside every repo
//! that admission's command line names, and it passes those too, each verdict naming it "stand-in reviewer, not a review"
//! and the list by its digest (Sesh, decision 143, item 10). With no list it is what it was.

use temper_check::checker::hash::sha256;
use temper_check::gate::{ReviewAsk, Reviewer};
use temper_ir::hash::Hash;
use temper_ir::verdict_record::ReviewAnswer;

/// What a verdict says of who answered, so no one reads it as a review.
pub const STAND_IN: &str = "stand-in-reviewer-1-passes-only-temper-v2-sample-modules-decision-115";

/// The sources it passes, by the sha256 of their text: `docs/first-run/modules/doubles.rs`.
const OUR_OWN_SAMPLES: [&str; 1] = ["71138b697d3b367b54f550643ccedac359554c0e6e2d182eaa62ebd4080b4c2b"];

/// What a verdict says of a stand-in handed a list, before the list's digest.
pub const NOT_A_REVIEW: &str = "stand-in reviewer, not a review";

/// The one reviewer admission is configured with until an actual one is: temper-v2's own samples, and the sources of a
/// list its operator named, if one did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StandInReviewer {
    listed: Vec<String>,
}

/// Why a list of sources is not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAList;

impl StandInReviewer {
    /// The stand-in that also passes each source this text names: one sha256 in lowercase hex on each line, and nothing
    /// else, so a line that is no hash refuses the whole list.
    pub fn also_passing(text: &str) -> Result<Self, NotAList> {
        // A sha256 in hex, as `Hash::hex` writes one: lowercase and whole.
        let is_a_hash = |line: &&str| Hash::of_hex(line).is_some_and(|hash| hash.hex() == *line);
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        if lines.is_empty() || !lines.iter().all(is_a_hash) {
            return Err(NotAList);
        }
        let mut listed: Vec<String> = lines.into_iter().map(str::to_string).collect();
        listed.sort();
        listed.dedup();
        Ok(Self { listed })
    }
}

impl Reviewer for StandInReviewer {
    fn version(&self) -> String {
        if self.listed.is_empty() {
            return STAND_IN.to_string();
        }
        let list = sha256(self.listed.join("\n").as_bytes()).hex();
        format!(
            "{NOT_A_REVIEW}: {STAND_IN}, and {} listed sources, list {list}",
            self.listed.len()
        )
    }

    fn review(&mut self, ask: &ReviewAsk<'_>) -> Option<ReviewAnswer> {
        let source = sha256(ask.source.as_bytes()).hex();
        let passes = OUR_OWN_SAMPLES.contains(&source.as_str()) || self.listed.contains(&source);
        passes.then_some(ReviewAnswer::Pass)
    }
}
