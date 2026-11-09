//! What one search runs over: S-VERIFY-04's bounds, worked out from a rule and shared with the
//! reference checkers.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::limits::{
    RECORDS_A_RULE_COMPARES, RECORDS_A_RULE_MENTIONS, RECORDS_MESSAGES_CONNECT, RENAMINGS_PER_STATE,
};
use temper_step::explore::{
    AppFacts, InputKind, InputValue, InputValues, Instance, RecordSlots, Renaming, RuleFacts, RuleKind,
};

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

/// Every id an input may name: each of the type's records here, one id no record has and, for a first
/// move, one more that no record has yet.
fn id_candidates<V: InputValue>(slots: core::ops::Range<usize>, slot_count: usize, first_move: bool) -> Vec<V> {
    let mut values: Vec<V> = slots.map(V::id).collect();
    values.push(V::id(slot_count));
    if first_move {
        values.push(V::id(slot_count.saturating_add(1)));
    }
    values
}

/// The types a rule names, and every other type messages connect to them, followed both ways.
fn types_of<V>(facts: &AppFacts<V>, rule: &RuleFacts) -> Vec<usize> {
    let mut types: Vec<usize> = Vec::new();
    for record_type in rule.mentions.iter().chain(&rule.compares) {
        if !types.contains(record_type) {
            types.push(*record_type);
        }
    }
    let mut next = 0;
    while let Some(record_type) = types.get(next).copied() {
        next = next.saturating_add(1);
        for (from, to) in &facts.messages {
            let other = if *from == record_type {
                *to
            } else if *to == record_type {
                *from
            } else {
                continue;
            };
            if !types.contains(&other) {
                types.push(other);
            }
        }
    }
    types.sort_unstable();
    types
}

/// A send with no path claims its receiver never refuses it, whether or not any rule's search gets to it
/// (S-WORK-12). So each set of types that messages connect and that no rule's search holds is searched
/// as a rule naming them all would be, named for them.
pub fn sends_no_rule_reaches<V>(facts: &AppFacts<V>) -> Vec<RuleFacts> {
    let mut reached: Vec<usize> = Vec::new();
    for rule in &facts.rules {
        reached.extend(types_of(facts, rule));
    }
    let mut unreached = Vec::new();
    for (from, _) in &facts.messages {
        if reached.contains(from) {
            continue;
        }
        let sender = RuleFacts {
            name: String::new(),
            kind: RuleKind::Safety,
            mentions: alloc::vec![*from],
            compares: Vec::new(),
        };
        let mentions = types_of(facts, &sender);
        reached.extend(&mentions);
        let names = mentions
            .iter()
            .filter_map(|record_type| facts.record_types.get(*record_type));
        let names: Vec<&str> = names.map(String::as_str).collect();
        unreached.push(RuleFacts {
            name: alloc::format!("the sends of {}", names.join(", ")),
            kind: RuleKind::Safety,
            mentions,
            compares: Vec::new(),
        });
    }
    unreached
}

/// The records and input values of one rule's search: at least 2 records of each type it mentions, 3
/// when it compares records of that type and 1 of every other type connected by messages, and for each
/// input the values it tries.
pub fn instance_for<V: InputValue>(facts: &AppFacts<V>, rule: &RuleFacts) -> Instance<V> {
    let mut first_slot: usize = 0;
    let mut records = Vec::new();
    for record_type in types_of(facts, rule) {
        let limit = if rule.compares.contains(&record_type) {
            RECORDS_A_RULE_COMPARES
        } else if rule.mentions.contains(&record_type) {
            RECORDS_A_RULE_MENTIONS
        } else {
            RECORDS_MESSAGES_CONNECT
        };
        let count = usize::try_from(limit.value().0).unwrap_or(usize::MAX);
        records.push(RecordSlots {
            record_type,
            first_slot,
            count,
        });
        first_slot = first_slot.saturating_add(count);
    }
    let mut instance = Instance {
        records,
        inputs: Vec::new(),
    };
    for (input, facts) in facts.inputs.iter().enumerate() {
        let values = match &facts.kind {
            InputKind::Unbounded { constants } => input_candidates(constants),
            InputKind::Wide { small_set } => small_set.clone(),
            InputKind::Id {
                record_type,
                first_move,
            } => id_candidates(instance.slots_of(*record_type), first_slot, *first_move),
        };
        instance.inputs.push(InputValues { input, values });
    }
    instance
}

/*@ data { @*/

/// The renamings a search tries on each state, and the record types it had to leave out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamings {
    /// The identity comes first.
    pub all: Vec<Renaming>,
    pub not_renamed: Vec<usize>,
}

/*@ } @*/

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
