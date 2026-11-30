//! Lean's model of the search (C-12) against the production explorer, on the same random systems. Each line of
//! a `.systems` file under `proofs/lean/explorer/agreement` is one system, and the same line of its
//! `.endings` file is what Lean's `explore` says of it: how it ended, the depth, the states, the actions
//! never enabled, and a violation's concrete run. `proofs/lean/explorer/check.sh` holds Lean to that file and
//! this holds the explorer to it, so the checks need no Lean.
//!
//! One difference is known, and it is counted here and not hidden. Each move tried counts as an explored
//! state in the explorer (S-VERIFY-04), and Lean has no count of moves, or any ending for an action past its
//! budget. So a search those stop can end sooner than Lean's. `CUT_SHORT_BY_MOVES` says how many do, and
//! such a search must claim no more than Lean's does. Anything else that differs fails, and so does a change
//! in that count, up or down. When Lean counts moves, these go to none.

use std::collections::BTreeMap;
use std::fmt::Debug;

use temper_check::explorer::report::{BudgetKind, Ending, Report};
use temper_check::explorer::search::{SearchLimits, Shortcut, search};
use temper_check::explorer::store::{Inserted, StateStore};
use temper_ir::limits::{Bytes, Count, Levels};
use temper_step::explore::{
    AppFacts, ExploreStep, Instance, PendingRow, RecordSlots, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

use crate::compare::Log;

const KEPT: &str = "proofs/lean/explorer/agreement";

/// `Agreement.lean` reads the same number for a system that has no bytes budget of its own.
const NO_BYTES_BUDGET: u64 = 1 << 40;

/// Each set of systems, and how many of them end sooner than Lean's only because moves tried are counted.
/// The bytes set has room for every move, so there it is none, and all 6,000 must end as Lean's do.
const CUT_SHORT_BY_MOVES: [(&str, usize); 3] = [("bytes", 0), ("plain", 1_356), ("sym", 2_783)];

/// States with no record in them, and one move for each edge.
struct Plain {
    states: u8,
    starts: Vec<u8>,
    edges: Vec<(u8, u8)>,
    bad: Vec<u8>,
}

fn facts(record_types: Vec<String>, mentions: Vec<usize>, compares: Vec<usize>) -> AppFacts<i64> {
    AppFacts {
        record_types,
        messages: vec![],
        actions: (0..4).map(|action| format!("a{action}")).collect(),
        action_inputs: vec![],
        branches: vec![],
        inputs: vec![],
        rules: vec![RuleFacts {
            name: "r".to_string(),
            kind: RuleKind::Safety,
            mentions,
            compares,
            at_least: 0,
        }],
    }
}

impl ExploreStep for Plain {
    type State = u8;
    type Move = u32;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        facts(vec![], vec![], vec![])
    }

    fn start(&self, _: &Instance<i64>) -> Vec<u8> {
        self.starts.clone()
    }

    fn app_moves(&self, _: &Instance<i64>, state: &u8, moves: &mut Vec<u32>) {
        let from_here = (0..self.edges.len()).filter(|edge| self.edges[*edge].0 == *state);
        moves.extend(from_here.map(|edge| edge as u32));
    }

    fn pending(&self, _: &Instance<Self::Value>, _: &u8, _: &mut Vec<PendingRow<u32>>) {}

    fn step(&self, state: &u8, one_move: &u32, _: &mut Taken) -> Option<u8> {
        let (from, to) = *self.edges.get(*one_move as usize)?;
        (from == *state && to < self.states).then_some(to)
    }

    fn action_of(&self, one_move: &u32) -> usize {
        (*one_move % 3) as usize
    }

    fn rule_at(&self, _: usize, state: &u8) -> RuleAt {
        if self.bad.contains(state) {
            RuleAt::Broken
        } else {
            RuleAt::Holds
        }
    }

    fn encode(&self, state: &u8, _: &Renaming, bytes: &mut Vec<u8>) {
        bytes.push(*state);
    }

    fn decode(&self, bytes: &[u8]) -> Option<u8> {
        bytes.first().copied()
    }

    fn rename_move(&self, one_move: &u32, _: &Renaming) -> u32 {
        *one_move
    }
}

/// Three records of one type, each holding 0, 1 or 2, where the guard and the rule read only how many
/// hold what: so renaming is harmless. A move writes one value to one record.
struct Records {
    starts: Vec<[u8; 3]>,
    guard: Vec<bool>,
    bad: Vec<bool>,
}

/// Which of the ten ways to hold three values this state is, whichever record holds which.
fn holding(state: &[u8; 3]) -> usize {
    const WAYS: [[u8; 3]; 10] = [
        [0, 0, 0],
        [0, 0, 1],
        [0, 0, 2],
        [0, 1, 1],
        [0, 1, 2],
        [0, 2, 2],
        [1, 1, 1],
        [1, 1, 2],
        [1, 2, 2],
        [2, 2, 2],
    ];
    let mut sorted = *state;
    sorted.sort();
    WAYS.iter()
        .position(|way| *way == sorted)
        .expect("values are 0, 1 or 2")
}

impl ExploreStep for Records {
    type State = [u8; 3];
    type Move = u32;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        facts(vec!["record".to_string()], vec![0], vec![0])
    }

    fn start(&self, _: &Instance<i64>) -> Vec<[u8; 3]> {
        self.starts.clone()
    }

    fn app_moves(&self, _: &Instance<i64>, _: &[u8; 3], moves: &mut Vec<u32>) {
        moves.extend(0..9);
    }

    fn pending(&self, _: &Instance<Self::Value>, _: &[u8; 3], _: &mut Vec<PendingRow<u32>>) {}

    fn step(&self, state: &[u8; 3], one_move: &u32, _: &mut Taken) -> Option<[u8; 3]> {
        let (slot, value) = ((*one_move / 3) as usize, (*one_move % 3) as u8);
        let allowed = self.guard[holding(state) * 9 + state[slot] as usize * 3 + value as usize];
        allowed.then(|| {
            let mut next = *state;
            next[slot] = value;
            next
        })
    }

    fn action_of(&self, one_move: &u32) -> usize {
        (*one_move % 3) as usize
    }

    fn rule_at(&self, _: usize, state: &[u8; 3]) -> RuleAt {
        if self.bad[holding(state)] {
            RuleAt::Broken
        } else {
            RuleAt::Holds
        }
    }

    fn encode(&self, state: &[u8; 3], renaming: &Renaming, bytes: &mut Vec<u8>) {
        let mut renamed = [0; 3];
        for (slot, value) in state.iter().enumerate() {
            renamed[renaming.to(slot)] = *value;
        }
        bytes.extend(renamed);
    }

    fn decode(&self, bytes: &[u8]) -> Option<[u8; 3]> {
        bytes.try_into().ok()
    }

    fn rename_move(&self, one_move: &u32, renaming: &Renaming) -> u32 {
        renaming.to((*one_move / 3) as usize) as u32 * 3 + *one_move % 3
    }
}

fn limits(depth: u64, states: u64, bytes_per_state: u64) -> SearchLimits {
    SearchLimits {
        max_depth: Levels(depth),
        max_states: Count(states),
        states_budget: BudgetKind::StatesPerRule,
        bytes_per_state: Bytes(bytes_per_state),
    }
}

/// How `Agreement.lean` prints a report. An ending Lean doesn't have prints as itself, and so differs.
fn line<M: Debug>(report: &Report<M>) -> String {
    let ending = match &report.ending {
        Ending::Broken(run) => format!("Broken {:?} {:?}", run.start, run.moves),
        Ending::Exhausted => "Exhausted".to_string(),
        Ending::HitDepthBound => "HitDepthBound".to_string(),
        Ending::RanOutOfBudget(BudgetKind::BytesPerState) => "RanOutOfBytes".to_string(),
        Ending::RanOutOfBudget(_) => "RanOutOfStates".to_string(),
        other => format!("{other:?}"),
    };
    let never: Vec<&str> = report
        .never_enabled
        .iter()
        .map(|name| name.trim_start_matches('a'))
        .collect();
    format!(
        "{ending} depth={} states={} never={never:?}",
        report.depth_reached, report.states
    )
    .replace('"', "")
    .replace(", ", ",")
}

/// What the explorer said of one system.
struct Said {
    line: String,
    /// A budget of explored states stopped it, as only moves tried could have, or an action was past it.
    by_moves: bool,
}

fn run_one<S: ExploreStep>(step: &S, instance: &Instance<S::Value>, shortcut: Shortcut, limits: &SearchLimits) -> Said {
    let report = search(step, instance, Some(0), shortcut, limits).report;
    let by_moves = match report.ending {
        Ending::RanOutOfBudget(BudgetKind::StatesPerRule) => report.tried >= limits.max_states.0,
        Ending::AssignmentsPastBudget { .. } => true,
        _ => false,
    };
    Said {
        line: line(&report),
        by_moves,
    }
}

/// The number after this label in a printed line.
fn number_after(line: &str, label: &str) -> Option<u64> {
    line.split(' ').find_map(|word| word.strip_prefix(label)?.parse().ok())
}

/// Whether a search claims no more than another: no deeper, and no more states.
fn claims_no_more(line: &str, than: &str) -> bool {
    let at_most = |label| match (number_after(line, label), number_after(than, label)) {
        (Some(mine), Some(theirs)) => mine <= theirs,
        _ => false,
    };
    at_most("depth=") && at_most("states=")
}

/// What the explorer says of one system, as `Agreement.lean` prints it.
fn explore(system: &str) -> Result<Said, String> {
    let mut words = system.split(' ');
    let kind = words.next();
    let mut number = || -> Result<u64, String> {
        let word = words
            .next()
            .ok_or_else(|| format!("a system ends too soon: {system}"))?;
        word.parse().map_err(|_| format!("not a number, {word}, in: {system}"))
    };
    match kind {
        Some("P") => {
            let (depth, max_states, bytes, states) = (number()?, number()?, number()?, number()? as u8);
            let starts = number()?;
            let starts = (0..starts)
                .map(|_| Ok(number()? as u8))
                .collect::<Result<_, String>>()?;
            let edges = number()?;
            let edges = (0..edges)
                .map(|_| Ok((number()? as u8, number()? as u8)))
                .collect::<Result<_, String>>()?;
            let bad = number()?;
            let bad = (0..bad).map(|_| Ok(number()? as u8)).collect::<Result<_, String>>()?;
            let system = Plain {
                states,
                starts,
                edges,
                bad,
            };
            let instance = Instance {
                records: vec![],
                inputs: vec![],
            };
            let limits = limits(depth, max_states, bytes);
            Ok(run_one(&system, &instance, Shortcut::None, &limits))
        }
        Some("S") => {
            let (depth, max_states) = (number()?, number()?);
            let starts = number()?;
            let starts = (0..starts)
                .map(|_| Ok([number()? as u8, number()? as u8, number()? as u8]))
                .collect::<Result<_, String>>()?;
            let guard = (0..90).map(|_| Ok(number()? == 1)).collect::<Result<_, String>>()?;
            let bad = (0..10).map(|_| Ok(number()? == 1)).collect::<Result<_, String>>()?;
            let system = Records { starts, guard, bad };
            let instance = Instance {
                records: vec![RecordSlots {
                    record_type: 0,
                    first_slot: 0,
                    count: 3,
                }],
                inputs: vec![],
            };
            let limits = limits(depth, max_states, NO_BYTES_BUDGET);
            Ok(run_one(&system, &instance, Shortcut::Renaming, &limits))
        }
        _ => Err(format!("not a system: {system}")),
    }
}

/// Holds one set of systems to what Lean says of them.
fn one_set(set: &str, cut_short_allowed: usize, log: &mut Log) -> Result<(), String> {
    let read = |file: String| std::fs::read_to_string(&file).map_err(|why| format!("{file}: {why}"));
    let systems = read(format!("{KEPT}/{set}.systems"))?;
    let endings = read(format!("{KEPT}/{set}.endings"))?;
    let systems: Vec<&str> = systems.lines().collect();
    let endings: Vec<&str> = endings.lines().collect();
    if systems.is_empty() || systems.len() != endings.len() {
        return Err(format!(
            "{set}: {} systems and {} endings",
            systems.len(),
            endings.len()
        ));
    }
    let mut same = BTreeMap::new();
    let (mut differ, mut cut_short) = (0_usize, 0_usize);
    for (nth, (system, lean)) in systems.iter().zip(&endings).enumerate() {
        let said = explore(system)?;
        if said.line == *lean {
            let ending = lean.split(' ').next().unwrap_or_default().to_string();
            *same.entry(ending).or_insert(0_usize) += 1;
        } else if said.by_moves && claims_no_more(&said.line, lean) {
            cut_short += 1;
        } else {
            differ += 1;
            if differ <= 3 {
                println!(
                    "{set} system {nth}: {system}\n  explorer: {}\n  lean:     {lean}",
                    said.line
                );
            }
        }
    }
    log.check(
        differ == 0,
        format!(
            "{set}: of {} random systems, {} end as Lean's do, {same:?}, and {differ} differ otherwise than by \
             moves tried",
            systems.len(),
            same.values().sum::<usize>()
        ),
    );
    log.check(
        cut_short == cut_short_allowed,
        format!(
            "{set}: {cut_short} end sooner than Lean's, claiming no more, because Lean doesn't count moves \
             tried, and {cut_short_allowed} are known to"
        ),
    );
    Ok(())
}

/// Lean's `keepNew` leaves the store as it was when a state is there already. So must the production one: what the
/// bytes budget reads depends on what is stored and nothing else, at any size of the table. That includes 1
/// and 2, where the table is full when it is looked in.
fn a_state_already_stored_spends_nothing(log: &mut Log) {
    let mut store = StateStore::default();
    let mut spent = 0_u64;
    for n in 0..1_000_u64 {
        let bytes = n.to_le_bytes();
        store.insert(&bytes, None, 0);
        let before = store.stored_bytes();
        if store.insert(&bytes, None, 0) != Inserted::Seen(n as u32) || store.stored_bytes() != before {
            spent += 1;
        }
    }
    log.check(
        spent == 0,
        format!("seeing a state again spends nothing, as the table grows through 1,000 states: {spent} did"),
    );
}

pub fn run(log: &mut Log) -> Result<(), String> {
    a_state_already_stored_spends_nothing(log);
    for (set, cut_short) in CUT_SHORT_BY_MOVES {
        one_set(set, cut_short, log)?;
    }
    Ok(())
}
