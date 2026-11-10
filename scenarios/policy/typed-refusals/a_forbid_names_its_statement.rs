//! covers = ["S-POLICY-06", "S-POLICY-01"]
//! route = "dst"
//!
//! v1's denials read "denied by policy: policy2518, policy2538", so nobody knew which rule fired. A refusal a forbid
//! decided names that statement, by a name that comes from what it says and not from where it sits: moving a statement
//! keeps its name, and changing what it says gives it another. Nothing in this version passes a forbid with no
//! condition, one with a condition passes where it doesn't hold, and no decision ever overrides one, so neither says
//! to ask. The move a refusal says would pass does pass. Then each refusal is asked again under the seed's faults,
//! recovery included, beside reads of the ticket, and must read the same whenever it is answered.
use super::desk::{
    BOB, CAP_LINE, Drawn, Script, Served, ServedChanged, ServedMoved, could_not_start, int, one_node, person,
    read_request,
};
use crate::Ending;
use temper_kernel::commit::MoveTable;
use temper_kernel::refusal::{HowToAsk, RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Failure, Schedule};

/// The name a forbid of `Purge` gets under this table, which must say this of what would pass.
fn name_of_the_forbid<T: MoveTable>(seed: u64, would_pass: WouldLetThrough) -> Result<String, Ending> {
    let mut script = Script::<T>::start(seed, one_node()).map_err(could_not_start)?;
    let mut held = None;
    let went = (|| -> Result<(), Failure> {
        script.opened("t1", 0)?;
        let told = script.refused(&person(BOB), "Purge", "t1", vec![])?;
        let RefusedBy::Statement { name } = &told.refused_by else {
            return script.fail(format!("a forbid decided this, and its refusal names none: {told:?}"));
        };
        let wanted = TypedRefusal {
            refused_by: told.refused_by.clone(),
            would_pass,
            how_to_ask: HowToAsk::NoDecisionHelps,
        };
        script.is(&told, &wanted)?;
        if !told.words().contains(name) {
            return script.fail(format!("a refusal's words must come from its fields: {}", told.words()));
        }
        held = Some(name.clone());
        let purge = script.drawn_move(&person(BOB), "Purge", "t1", vec![]);
        let read = Drawn::Read("t1".to_owned(), read_request(&person(BOB), "t1"));
        script.under_faults(vec![(purge, told)], vec![read])
    })();
    match (went, held) {
        (Ok(()), Some(name)) => Ok(name),
        (went, _) => Err(script.ended(went)),
    }
}

/// A forbid with a condition passes where it doesn't hold.
fn a_condition_can_stop_holding(seed: u64) -> Ending {
    let mut script = match Script::<Served>::start(seed, one_node()) {
        Ok(script) => script,
        Err(failure) => return could_not_start(failure),
    };
    let mut rng = Schedule::stream(seed, "a_forbid_names_its_statement");
    let draw = i128::try_from(rng.choose(100)).unwrap_or(0);
    let went = (|| -> Result<(), Failure> {
        script.opened("t1", 0)?;
        let bob = person(BOB);
        let told = script.refused(&bob, "Cap", "t1", vec![("n", int(CAP_LINE + 1 + draw))])?;
        let RefusedBy::Statement { .. } = &told.refused_by else {
            return script.fail(format!("a forbid decided this, and its refusal names none: {told:?}"));
        };
        if told.would_pass != WouldLetThrough::ForbidNoLongerHolding || told.how_to_ask != HowToAsk::NoDecisionHelps {
            return script.fail(format!(
                "a forbid with a condition must say so, and no decision helps: {told:?}"
            ));
        }
        script.applies(&bob, "Cap", "t1", vec![("n", int(CAP_LINE))])?;
        let past_the_line = script.drawn_move(&bob, "Cap", "t1", vec![("n", int(CAP_LINE + 1 + draw))]);
        let read = Drawn::Read("t1".to_owned(), read_request(&bob, "t1"));
        script.under_faults(vec![(past_the_line, told)], vec![read])
    })();
    script.ended(went)
}

pub fn run(seed: u64) -> Ending {
    let first = match name_of_the_forbid::<Served>(seed, WouldLetThrough::Nothing) {
        Ok(name) => name,
        Err(ending) => return ending,
    };
    let moved = match name_of_the_forbid::<ServedMoved>(seed, WouldLetThrough::Nothing) {
        Ok(name) => name,
        Err(ending) => return ending,
    };
    let changed = match name_of_the_forbid::<ServedChanged>(seed, WouldLetThrough::ForbidNoLongerHolding) {
        Ok(name) => name,
        Err(ending) => return ending,
    };
    let ending = a_condition_can_stop_holding(seed);
    if ending.failed.is_some() {
        return ending;
    }
    if first != moved {
        return Ending::failed(
            ending.trace,
            format!("moving a statement changed its name: {first} and {moved}"),
        );
    }
    if first == changed {
        return Ending::failed(
            ending.trace,
            format!("changing what a statement says kept its name: {first}"),
        );
    }
    ending
}
