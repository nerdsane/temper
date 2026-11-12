//! `checks/48-explorer-same-answer` (S-VERIFY-04): the explorer's step answers each move of a state the same whether
//! the stepper it runs on has stepped other states first or none. A search runs every state on one stepper, which keeps
//! what a move came to and what it left pending under keys it works out (`AppOnTheStep`'s `runs`, `tries`,
//! `after_records` and `after_pending`), so a key that leaves out something the answer reads hands one state another
//! state's answer. Here each app below is walked breadth first, to a depth, through every search the explorer would run
//! on it (each rule's, and the sends no rule reaches), and every move of every state reached is stepped twice: on the one
//! stepper the whole walk shares, and on a stepper made for that state alone, each reading the state from its stored
//! bytes as the search does. The two must offer the same moves and give the same next state and the same marks, a
//! refused send and a refused action among them. Each app also says what its walk must find, as the made-records model
//! says of a make (decisions 146 and 191 (p)), since a wrong answer can be the same on both steppers, and that the walk
//! meets the case it is about: a delivery finding its record there, or makes landing under ids of their own. A walk cut
//! short at its state cap judged only part of what it would reach, so that is a check that could not run.
//!
//! The apps are the probes of three explorer faults (DST findings 197's stream, made-ids):
//! - `jot.qnt`: a desk mints a note at its first move and again from a row left as it was; the pending a minted make
//!   leaves was kept under a key without the records its stand-in id is read from (77c878698).
//! - `there2.qnt`: a refused make if missing goes back by its refused path when its record isn't there, and by its applied
//!   path when it is; that answer wasn't in the pending's key (1e9689abe).
//! - `there3.qnt` and `there4.qnt`: a make if missing with no applied path that finds its record there is told it is
//!   there, not refused, and goes back by no path.
//!
//! Exit 1 means a promise is broken, and exit 2 means this could not run.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_admission::explore_app::{AppMove, AppOnTheStep, AppState};
use temper_check::explorer::bounds::{instance_for, sends_no_rule_reaches};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::limits::Milliseconds;
use temper_step::explore::{ExploreStep, Instance, Renaming, RuleAt, RuleFacts, Taken, offered_moves};

/// How many moves deep each walk goes: each fault above shows by the sixth.
const DEPTH: usize = 7;
/// The most states one walk holds, past which it says so and stops.
const MOST_STATES: usize = 20_000;
/// How many moves the two steppers answer differently a walk shows in full; it counts the rest.
const SHOWN: usize = 3;

/// What an app's walk must find.
enum Wants {
    /// No move of any state reached is a refused send.
    NoRefusedSend,
    /// This rule is broken in some state reached.
    Broken(&'static str),
    /// This rule holds in every state reached.
    Holds(&'static str),
    /// Some delivery to a record of this type finds it there already, so the walk meets the case a make if missing's
    /// answer is.
    FindsThere(&'static str),
    /// Deliveries make at least this many records of this type, each under its own id.
    Makes(&'static str, usize),
}

const APPS: &[(&str, &[Wants])] = &[
    ("jot.qnt", &[Wants::NoRefusedSend, Wants::Makes("Note", 2)]),
    ("there2.qnt", &[Wants::NoRefusedSend, Wants::FindsThere("Item"), Wants::Broken("a_box_is_never_hit")]),
    ("there3.qnt", &[Wants::NoRefusedSend, Wants::FindsThere("Item")]),
    ("there4.qnt", &[Wants::NoRefusedSend, Wants::FindsThere("Item"), Wants::Holds("a_box_never_misses")]),
];

/// What one walk came to.
#[derive(Default)]
struct Walked {
    states: usize,
    stepped: usize,
    refused_sends: usize,
    broken: BTreeSet<String>,
    stopped: bool,
    /// How many moves the two steppers answered differently.
    differ: usize,
    /// Each record type a delivery found its record there already, with how many times.
    found_there: BTreeMap<String, usize>,
    /// Each record a delivery made, by its type and id.
    made: BTreeSet<(String, String)>,
}

fn main() -> ExitCode {
    let Some(dir) = std::env::args().nth(1) else {
        eprintln!("explorer-same-answer: needs the directory of its apps");
        return ExitCode::from(2);
    };
    let mut broken = Vec::new();
    for (file, wants) in APPS {
        let app = match app_of(&Path::new(&dir).join(file)) {
            Ok(app) => app,
            Err(why) => {
                eprintln!("explorer-same-answer: {file}: {why}");
                return ExitCode::from(2);
            }
        };
        let mut all = Walked::default();
        let shared = AppOnTheStep::new(app.clone());
        let facts = shared.facts();
        let searches: Vec<RuleFacts> = facts.rules.iter().cloned().chain(sends_no_rule_reaches(&facts)).collect();
        for search in &searches {
            let instance = instance_for(&facts, search);
            let walked = walk(&app, &shared, &instance, (file, &search.name), &mut broken);
            all.states += walked.states;
            all.stepped += walked.stepped;
            all.refused_sends += walked.refused_sends;
            all.broken.extend(walked.broken);
            for (record, times) in walked.found_there {
                *all.found_there.entry(record).or_default() += times;
            }
            all.made.extend(walked.made);
            if walked.stopped {
                // A walk cut short says nothing of what it didn't reach, so this could not run.
                eprintln!("explorer-same-answer: {file}, {}: stopped at {MOST_STATES} states", search.name);
                return ExitCode::from(2);
            }
        }
        println!(
            "explorer-same-answer: {file}: {} searches, {} states, {} moves stepped on both, {} refused sends, {} deliveries to a record there, {} records made, broken: {:?}",
            searches.len(),
            all.states,
            all.stepped,
            all.refused_sends,
            all.found_there.values().sum::<usize>(),
            all.made.len(),
            all.broken
        );
        if all.stepped == 0 {
            broken.push(format!("{file}: no move was stepped"));
        }
        for want in *wants {
            match want {
                Wants::NoRefusedSend if all.refused_sends > 0 => broken.push(format!(
                    "{file}: {} moves were refused sends, where a make if missing that finds its record is told it is there",
                    all.refused_sends
                )),
                Wants::Broken(rule) if !all.broken.contains(*rule) => {
                    broken.push(format!("{file}: {rule} was not found broken in {DEPTH} moves"))
                }
                Wants::Holds(rule) if all.broken.contains(*rule) => {
                    broken.push(format!("{file}: {rule} was found broken, where nothing breaks it"))
                }
                Wants::FindsThere(record) if !all.found_there.contains_key(*record) => broken.push(format!(
                    "{file}: no delivery to a record of {record} found it there, in {DEPTH} moves"
                )),
                Wants::Makes(record, most) if all.made.iter().filter(|(of, _)| of == record).count() < *most => {
                    broken.push(format!("{file}: deliveries made fewer than {most} records of {record}, in {DEPTH} moves"))
                }
                Wants::NoRefusedSend | Wants::Broken(_) | Wants::Holds(_) | Wants::FindsThere(_) | Wants::Makes(..) => {}
            }
        }
    }
    if broken.is_empty() {
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("explorer-same-answer: {line}");
    }
    ExitCode::FAILURE
}

fn app_of(path: &Path) -> Result<App, String> {
    let text = fs::read_to_string(path).map_err(|why| why.to_string())?;
    let text = generate_marked_part(&text).map_err(|why| format!("{why:?}"))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let files = [BundleFile { path: name, text }];
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(30_000),
    };
    load(&files, &ceilings).map(|admitted| admitted.ir).map_err(|why| format!("{why:?}"))
}

fn bytes_of(step: &AppOnTheStep, state: &AppState, renaming: &Renaming) -> Vec<u8> {
    let mut bytes = Vec::new();
    step.encode(state, renaming, &mut bytes);
    bytes
}

/// One search's walk, every move stepped on the shared stepper and on one of the state's own.
fn walk(
    app: &App,
    shared: &AppOnTheStep,
    instance: &Instance<<AppOnTheStep as ExploreStep>::Value>,
    (file, search): (&str, &str),
    broken: &mut Vec<String>,
) -> Walked {
    let facts = shared.facts();
    let identity = Renaming::identity(instance.slot_count());
    let mut walked = Walked::default();
    let mut seen: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut level: Vec<Vec<u8>> = Vec::new();
    for start in shared.start(instance) {
        let bytes = bytes_of(shared, &start, &identity);
        if seen.insert(bytes.clone()) {
            level.push(bytes);
        }
    }
    let said = |what: String, broken: &mut Vec<String>| broken.push(format!("{file}, {search}: {what}"));
    for depth in 0..DEPTH {
        let mut next_level = Vec::new();
        for bytes in &level {
            let Some(state) = shared.decode(bytes) else {
                said(format!("a stored state {depth} moves in does not decode"), broken);
                continue;
            };
            // A stepper of this state's own, which has stepped nothing, reading the state from its bytes as the shared one
            // does, so that nothing of the shared stepper's is in what it reads.
            let fresh = AppOnTheStep::new(app.clone());
            let Some(own) = fresh.decode(bytes) else {
                said(format!("a stored state {depth} moves in does not decode on a fresh stepper"), broken);
                continue;
            };
            broken_in(shared, &facts.rules, &state, &mut walked.broken);
            let (mut moves, mut own_moves): (Vec<AppMove>, Vec<AppMove>) = (Vec::new(), Vec::new());
            offered_moves(shared, instance, &state, &mut moves);
            offered_moves(&fresh, instance, &own, &mut own_moves);
            if moves != own_moves {
                said(format!("a state {depth} moves in is offered {moves:?} on the shared stepper and {own_moves:?} on its own"), broken);
                continue;
            }
            for one_move in &moves {
                let mut taken = Taken::none_of(facts.branches.len());
                let mut own_taken = Taken::none_of(facts.branches.len());
                let next = shared.step(&state, one_move, &mut taken);
                let own_next = fresh.step(&own, one_move, &mut own_taken);
                walked.stepped += 1;
                if next != own_next || taken != own_taken {
                    walked.differ += 1;
                }
                if (next != own_next || taken != own_taken) && walked.differ <= SHOWN {
                    said(
                        format!(
                            "{one_move:?}, {depth} moves in: the shared stepper gives {next:?} with {taken:?}, a fresh one {own_next:?} with {own_taken:?}"
                        ),
                        broken,
                    );
                }
                if taken.take_refused_send() {
                    walked.refused_sends += 1;
                }
                // What a delivery met: its record there already, or, applied and not refused, a record it made.
                if let AppMove::Deliver { row, .. } = one_move {
                    let there = state.record(&row.set, &row.record).is_some();
                    let refused = taken.take_refused_action();
                    if there {
                        *walked.found_there.entry(row.set.as_str().to_string()).or_default() += 1;
                    } else if next.is_some() && !refused {
                        walked.made.insert((row.set.as_str().to_string(), format!("{:?}", row.record)));
                    }
                }
                if let Some(next) = next {
                    let next_bytes = bytes_of(shared, &next, &identity);
                    if seen.insert(next_bytes.clone()) {
                        if seen.len() > MOST_STATES {
                            walked.stopped = true;
                            walked.states = seen.len();
                            if walked.differ > SHOWN {
                                said(format!("{} moves in all gave the two steppers different answers", walked.differ), broken);
                            }
                            return walked;
                        }
                        next_level.push(next_bytes);
                    }
                }
            }
        }
        level = next_level;
    }
    // The last level's rules, which no move was stepped from.
    for bytes in &level {
        if let Some(state) = shared.decode(bytes) {
            broken_in(shared, &facts.rules, &state, &mut walked.broken);
        }
    }
    walked.states = seen.len();
    if walked.differ > SHOWN {
        said(format!("{} moves in all gave the two steppers different answers", walked.differ), broken);
    }
    walked
}

/// Each rule this state breaks, by its name.
fn broken_in(step: &AppOnTheStep, rules: &[RuleFacts], state: &AppState, broken: &mut BTreeSet<String>) {
    for (rule, named) in rules.iter().enumerate() {
        if matches!(step.rule_at(rule, state), RuleAt::Broken) {
            broken.insert(named.name.clone());
        }
    }
}
