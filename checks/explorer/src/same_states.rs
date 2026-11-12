//! What makes the explorer's search on the real step cheap must leave it the same search, each held here to what it
//! saves the search from asking (S-VERIFY-04). A refusal at a move's source must be the step's refusal, and bytes written
//! under a renaming with no copy of the state must be the bytes of the state that renaming reaches. And the number of
//! states the real step reaches must be what TLC reaches, by count and by depth, on a module that keeps all a state keeps.

use std::collections::BTreeSet;

use temper_admission::explore_app::{AppMove, Pick};
use temper_check::explorer::bounds::{instance_for, renamings};
use temper_check::explorer::report::Ending;
use temper_check::explorer::search::{Shortcut, search};
use temper_ir::kinds::App;
use temper_step::explore::{ExploreStep, Instance, Renaming, Taken, offered_moves};

use crate::apps;
use crate::bar::sized;
use crate::compare::{Log, no_limits};
use crate::fixtures::{Known, Twin};
use crate::on_the_step::{Carried, Heard, NoTwin, OnStep, Shop, SmallApp, Timers, on_step};
use crate::tlc::Tlc;

/// How far one walk goes. It is every state of most of these, and a walk this long shows the rest.
const STATES_WALKED: usize = 1_500;
/// How many renamings of one state it tries.
const RENAMINGS_TRIED: usize = 24;

/// Every state from the starts, each with a run that reaches it, breadth first.
fn walk<A: SmallApp>(
    on: &OnStep<A>,
    instance: &Instance<<OnStep<A> as ExploreStep>::Value>,
) -> Vec<(usize, Vec<AppMove>)> {
    let starts = on.start(instance);
    let branches = on.facts().branches.len();
    let plain = Renaming::identity(instance.slot_count());
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    let mut states = Vec::new();
    for (place, start) in starts.iter().enumerate() {
        let mut bytes = Vec::new();
        on.encode(start, &plain, &mut bytes);
        if seen.insert(bytes) {
            found.push((place, Vec::new()));
            states.push(start.clone());
        }
    }
    let mut at = 0;
    let mut moves = Vec::new();
    while at < states.len() && states.len() < STATES_WALKED {
        offered_moves(on, instance, &states[at], &mut moves);
        for one_move in &moves {
            let Some(next) = on.step(&states[at], one_move, &mut Taken::none_of(branches)) else {
                continue;
            };
            let mut bytes = Vec::new();
            on.encode(&next, &plain, &mut bytes);
            if seen.insert(bytes) {
                let mut run = found[at].1.clone();
                run.push(one_move.clone());
                found.push((found[at].0, run));
                states.push(next);
            }
        }
        at += 1;
    }
    found
}

fn one_app<A: SmallApp>(small: A, name: &str, log: &mut Log, tally: &mut (u64, u64, u64)) {
    let on = on_step(small);
    let facts = on.facts();
    let branches = facts.branches.len();
    let mut instances: Vec<Instance<_>> = Vec::new();
    for rule in &facts.rules {
        let instance = instance_for(&facts, rule);
        if !instances.contains(&instance) {
            instances.push(instance);
        }
    }
    for instance in &instances {
        let starts = on.start(instance);
        let plain = Renaming::identity(instance.slot_count());
        let tried: Vec<Renaming> = renamings(instance).all.into_iter().take(RENAMINGS_TRIED).collect();
        let (mut wrong_refusals, mut wrong_bytes) = (0_u64, 0_u64);
        for (start, run) in walk(&on, instance) {
            let replay = |renaming: Option<&Renaming>| {
                let mut state = starts.get(start)?.clone();
                for one_move in &run {
                    let one_move =
                        renaming.map_or_else(|| one_move.clone(), |renaming| on.rename_move(one_move, renaming));
                    state = on.step(&state, &one_move, &mut Taken::none_of(branches))?;
                }
                Some(state)
            };
            let Some(state) = replay(None) else {
                log.check(
                    false,
                    format!("{name}: a run it walked does not go through the step again"),
                );
                continue;
            };
            let mut moves = Vec::new();
            offered_moves(&on, instance, &state, &mut moves);
            for one_move in &moves {
                let AppMove::Request { set, action, record, input } = one_move else {
                    continue;
                };
                if on.step.refused_at_its_source(&state, (set, action), record) {
                    tally.0 += 1;
                    wrong_refusals += u64::from(!on.step.step_refuses(&state, (set, action), record, input));
                } else {
                    tally.1 += 1;
                }
            }
            for renaming in &tried {
                let mut written = Vec::new();
                on.encode(&state, renaming, &mut written);
                // The same moves on the records the renaming sends them to reach the state it says that is.
                let Some(reached) = replay(Some(renaming)) else {
                    wrong_bytes += 1;
                    continue;
                };
                let mut bytes = Vec::new();
                on.encode(&reached, &plain, &mut bytes);
                wrong_bytes += u64::from(written != bytes);
                tally.2 += 1;
            }
        }
        log.check(
            wrong_refusals == 0 && wrong_bytes == 0,
            format!(
                "{name}: of what is refused at its source the step refuses all but {wrong_refusals}, and each renaming writes \
                 the bytes of the state it reaches but for {wrong_bytes}"
            ),
        );
    }
}

fn no_twin(app: fn() -> App) -> NoTwin {
    NoTwin(app)
}

/// The search's count of states is TLC's, and so its depth and each rule's answer, where TLC's module keeps what the
/// state keeps. `shop` leaves out which invoice a refusal comes from, so it can only say the two have one set of states
/// once that is left out of the step's too.
fn shop_is_as_many_as_tlc(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    let shop = on_step(Shop);
    for counts in [[2, 2], [3, 2], [2, 3]] {
        let instance = sized(&shop, &counts);
        let rules = shop.known();
        let names: Vec<&str> = rules.iter().map(|(name, _)| *name).collect();
        let constants = shop.constants(&instance);
        let by_tlc = tlc.safety(
            "shop_exact",
            &format!("{}-{}", counts[0], counts[1]),
            &constants,
            &names,
        )?;
        let found = search(&shop, &instance, None, Shortcut::None, &no_limits()).report;
        log.check(
            found.ending == Ending::Exhausted
                && found.states == by_tlc.states.len() as u64
                && found.depth_reached == by_tlc.depth,
            format!(
                "{} orders and {} invoices: the real step reaches {} states to depth {}, and TLC {} to depth {}",
                counts[0],
                counts[1],
                found.states,
                found.depth_reached,
                by_tlc.states.len(),
                by_tlc.depth
            ),
        );
        for (rule, known) in &rules {
            let at = shop.facts().rules.iter().position(|one| one.name == *rule);
            let report = search(&shop, &instance, at, Shortcut::None, &no_limits()).report;
            let moves = match &report.ending {
                Ending::Broken(run) => Some(run.moves.len()),
                _ => None,
            };
            let theirs = by_tlc.violations.get(*rule).map(|run| run.len().saturating_sub(1));
            let expected = match known {
                Known::FalseAt(moves) => usize::try_from(*moves).ok(),
                Known::Holds => None,
            };
            log.check(
                moves == theirs && moves == expected,
                format!("{rule}: the first bad run is {moves:?} moves, and {theirs:?} by TLC, as known"),
            );
        }
    }
    Ok(())
}

/// An app whose rules each compare a count of records with a number. TLC at what the rule's bound holds finds the first
/// bad run the search does, on the same states, and TLC at one fewer finds none, which is what the bound is there for.
#[derive(Clone, Copy)]
struct Counted;

impl SmallApp for Counted {
    const MODULE: &'static str = "counted";

    fn app(self) -> App {
        apps::counted()
    }

    fn constants(self, instance: &Instance<Pick>) -> Vec<String> {
        vec![
            format!("LampCount = {}", instance.slots_of(0).len()),
            format!("BinCount = {}", instance.slots_of(1).len()),
        ]
    }
}

fn counts_are_broken_at_the_bound(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    let on = on_step(Counted);
    let facts = on.facts();
    // What each rule takes to break, worked out here from what it says and not by the search's own code.
    for (rule, lamps, bins, moves, too_few) in [
        ("at_most_two_lit", 3, 0, 3, (2, 0)),
        ("at_most_three_lit", 4, 0, 4, (3, 0)),
        ("at_most_two_lit_or_full", 3, 3, 3, (1, 1)),
        ("weight_at_most_three", 4, 0, 4, (3, 0)),
        ("no_four_lit", 4, 0, 4, (3, 0)),
        ("at_most_four_lit", 5, 0, 5, (4, 0)),
    ] {
        let Some(at) = facts.rules.iter().position(|one| one.name == rule) else {
            log.check(false, format!("{rule}: no such rule"));
            continue;
        };
        let instance = instance_for(&facts, &facts.rules[at]);
        log.check(
            instance.slots_of(0).len() >= lamps && instance.slots_of(1).len() >= bins,
            format!(
                "{rule}: the search holds {} lamps and {} bins, and it takes {lamps} and {bins} to break",
                instance.slots_of(0).len(),
                instance.slots_of(1).len()
            ),
        );
        let mine = search(&on, &instance, Some(at), Shortcut::None, &no_limits()).report;
        let found = match &mine.ending {
            Ending::Broken(run) => Some(run.moves.len()),
            _ => None,
        };
        let by_tlc = tlc.safety("counted", rule, &on.constants(&instance), &[rule])?;
        let theirs = by_tlc.violations.get(rule).map(|run| run.len().saturating_sub(1));
        log.check(
            found == Some(moves) && theirs == found,
            format!("{rule}: the first bad run is {found:?} moves, and {theirs:?} by TLC at that size, and it takes {moves}"),
        );
        let reaches_all = search(&on, &instance, None, Shortcut::None, &no_limits()).report;
        log.check(
            reaches_all.states == by_tlc.states.len() as u64,
            format!(
                "{rule}: the search reaches {} states at that size and TLC {}",
                reaches_all.states,
                by_tlc.states.len()
            ),
        );
        // Too few to break it, and it holds for TLC, which is what the bound is there for.
        let fewer = [format!("LampCount = {}", too_few.0), format!("BinCount = {}", too_few.1)];
        let under = tlc.safety("counted", &format!("{rule}-fewer"), &fewer, &[rule])?;
        log.check(
            !under.violations.contains_key(rule),
            format!(
                "{rule}: TLC at {} lamps and {} bins finds nothing, so that many would miss it",
                too_few.0, too_few.1
            ),
        );
    }
    // A number no search could reach asks for no such instance.
    if let Some(rule) = facts.rules.iter().find(|one| one.name == "at_most_a_million_lit") {
        let instance = instance_for(&facts, rule);
        log.check(
            instance.slots_of(0).len() == 2,
            format!(
                "a rule's number past what a search could reach keeps the {} records it names",
                instance.slots_of(0).len()
            ),
        );
    }
    Ok(())
}

pub fn run(tlc: &Tlc, log: &mut Log) -> Result<(), String> {
    counts_are_broken_at_the_bound(tlc, log)?;
    let mut tally = (0, 0, 0);
    one_app(Shop, "shop", log, &mut tally);
    one_app(Timers, "timers", log, &mut tally);
    one_app(Carried, "carried", log, &mut tally);
    one_app(Heard, "heard", log, &mut tally);
    for (name, app) in [
        ("door", apps::door as fn() -> App),
        ("jobs", apps::jobs),
        ("polls", apps::polls),
        ("ordered", apps::ordered),
        ("every kind of input", apps::every_kind_of_input),
        ("answers by cause", apps::answers_by_cause),
        ("answer bound", apps::answer_bound),
        ("bound by rules", apps::bound_by_rules),
        ("booked", apps::booked),
        ("a fire it refuses", apps::a_fire_it_refuses),
        ("sees only itself", apps::sees_only_itself),
    ] {
        one_app(no_twin(app), name, log, &mut tally);
    }
    let (refused, went_on, renamed) = tally;
    log.check(
        refused > 100 && went_on > 100 && renamed > 100,
        format!(
            "that saw something: {refused} moves refused at their source, {went_on} that went on to the step, and {renamed} \
             states written under a renaming"
        ),
    );
    shop_is_as_many_as_tlc(tlc, log)
}
