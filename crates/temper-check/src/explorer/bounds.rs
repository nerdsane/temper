//! What one search runs over: S-VERIFY-04's bounds, worked out from a rule and shared with the
//! reference checkers.

use alloc::vec::Vec;

use temper_ir::limits::{RECORDS_A_RULE_COMPARES, RECORDS_A_RULE_MENTIONS, RENAMINGS_PER_STATE};
use temper_step::explore::{AppFacts, InputKind, InputValue, InputValues, Instance, RecordSlots, Renaming, RuleFacts};

/// For an unbounded input: the constants that guards and rules compare it with, each plus and minus
/// one, and one fresh value, in order. The fresh value is one that nothing compares it with.
pub fn input_candidates<V: InputValue>(constants: &[V]) -> Vec<V> {
    let mut values = Vec::new();
    for constant in constants {
        values.extend(constant.minus_one());
        values.push(constant.clone());
        values.extend(constant.plus_one());
    }
    values.sort();
    values.dedup();
    let fresh = match (values.first(), values.last()) {
        (Some(smallest), Some(largest)) => largest.plus_one().or_else(|| smallest.minus_one()),
        _ => Some(V::first()),
    };
    values.extend(fresh);
    values.sort();
    values
}

/// The records and input values of one rule's search: at least 2 records of each type it mentions and
/// 3 when it compares records of that type, and for each input the values it tries.
pub fn instance_for<V: InputValue>(facts: &AppFacts<V>, rule: &RuleFacts) -> Instance<V> {
    let mut types: Vec<usize> = rule.mentions.iter().chain(&rule.compares).copied().collect();
    types.sort_unstable();
    types.dedup();
    let mut first_slot: usize = 0;
    let mut records = Vec::new();
    for record_type in types {
        let limit = if rule.compares.contains(&record_type) {
            RECORDS_A_RULE_COMPARES
        } else {
            RECORDS_A_RULE_MENTIONS
        };
        let count = usize::try_from(limit.value().0).unwrap_or(usize::MAX);
        records.push(RecordSlots {
            record_type,
            first_slot,
            count,
        });
        first_slot = first_slot.saturating_add(count);
    }
    let values = facts.inputs.iter().enumerate().map(|(input, facts)| InputValues {
        input,
        values: match &facts.kind {
            InputKind::Unbounded { constants } => input_candidates(constants),
            InputKind::Wide { small_set } => small_set.clone(),
        },
    });
    Instance {
        records,
        inputs: values.collect(),
    }
}

/// The renamings a search tries on each state, and the record types it had to leave out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamings {
    /// The identity comes first.
    pub all: Vec<Renaming>,
    pub not_renamed: Vec<usize>,
}

/// Every order of one type's slots, with their own order first.
fn orders_of(records: &RecordSlots) -> Vec<Vec<usize>> {
    let mut orders: Vec<Vec<usize>> = alloc::vec![Vec::new()];
    for slot in records.first_slot..records.first_slot.saturating_add(records.count) {
        let mut longer = Vec::new();
        for order in &orders {
            for place in (0..=order.len()).rev() {
                let mut next = order.clone();
                next.insert(place, slot);
                longer.push(next);
            }
        }
        orders = longer;
    }
    orders
}

/// Every renaming of records within their types, as far as `RENAMINGS_PER_STATE` allows. Renaming fewer
/// types is as sound as renaming them all and only costs states, so the types past it stay as they are.
pub fn renamings<V>(instance: &Instance<V>) -> Renamings {
    let most = usize::try_from(RENAMINGS_PER_STATE.value().0).unwrap_or(usize::MAX);
    let mut forwards: Vec<Vec<usize>> = alloc::vec![(0..instance.slot_count()).collect()];
    let mut not_renamed = Vec::new();
    for records in &instance.records {
        let orderings = (1..=records.count).try_fold(1_usize, |total, n| total.checked_mul(n));
        let fits = orderings
            .and_then(|orderings| orderings.checked_mul(forwards.len()))
            .is_some_and(|product| product <= most);
        if !fits {
            not_renamed.push(records.record_type);
            continue;
        }
        let orders = orders_of(records);
        let mut grown = Vec::new();
        for forward in &forwards {
            for order in &orders {
                let mut next = forward.clone();
                let places = next.iter_mut().skip(records.first_slot);
                for (place, target) in places.zip(order) {
                    *place = *target;
                }
                grown.push(next);
            }
        }
        forwards = grown;
    }
    Renamings {
        all: forwards.into_iter().filter_map(Renaming::sending).collect(),
        not_renamed,
    }
}
