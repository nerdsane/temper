//! A move past the rule checks: the step over values is private, so only `step` runs it (S-VERIFY-06).
use temper_step::on_values::{MoveFacts, OnValues};

pub fn no_rule_runs(facts: MoveFacts<'_>) -> OnValues<'_> {
    OnValues::new(facts)
}
