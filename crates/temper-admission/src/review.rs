//! The stand-in reviewer (S-VERIFY-08's default, Sesh's decision 115): for temper-v2's own sample modules only, and named
//! as a stand-in in every verdict that holds its answer. It passes a module whose source is one of those samples, word for
//! word, and gives no answer on anything else, so every other module is refused with the reviewer's silence, which is never
//! stored, and a real reviewer slots in at the same seam later and is asked afresh.

use temper_check::checker::hash::sha256;
use temper_check::gate::{ReviewAsk, Reviewer};
use temper_ir::verdict_record::ReviewAnswer;

/// What a verdict says of who answered, so no one reads it as a review.
pub const STAND_IN: &str = "stand-in-reviewer-1-passes-only-temper-v2-sample-modules-decision-115";

/// The sources it passes, by the sha256 of their text: `docs/first-run/modules/doubles.rs`.
const OUR_OWN_SAMPLES: [&str; 1] = ["71138b697d3b367b54f550643ccedac359554c0e6e2d182eaa62ebd4080b4c2b"];

/// The one reviewer admission is configured with until a real one is.
pub struct StandInReviewer;

impl Reviewer for StandInReviewer {
    fn version(&self) -> String {
        STAND_IN.to_string()
    }

    fn review(&mut self, ask: &ReviewAsk<'_>) -> Option<ReviewAnswer> {
        let source = sha256(ask.source.as_bytes()).hex();
        OUR_OWN_SAMPLES.contains(&source.as_str()).then_some(ReviewAnswer::Pass)
    }
}
