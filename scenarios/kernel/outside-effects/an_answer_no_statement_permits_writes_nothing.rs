//! covers = ["S-AUTH-07", "S-WORK-07"]
//! route = "dst"
//!
//! An effect's final outcome runs its declared move as whoever the asking commit stored, and the door decides that move
//! as any other. So an app that lets an agent pay and names nothing that answers the payment gets the far side's answer
//! and writes nothing of it: the outcome is journaled with its refusal, the status stays, and the effect is over. On
//! every view of every log, under the seed's faults on the nodes, nothing but the payment's own move wrote a record.
use std::collections::BTreeSet;

use super::world::{KEYED, address_of, app, charge_target, done_answer, doors, name, the_agent};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::effects::{EffectEntry, EffectOutcome};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::outside::{Outside, Turn};
use temper_sim::{Event, Failure, NodeView, Options, OutsideWork, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

const HOST_OF_KEYED: &str = "keyed.declared.example";
/// How long the seed's faults run, and how many payments its workload makes under them.
const STEPS_UNDER_FAULTS: usize = 3_000;
const MOST_PAYMENTS: u64 = 12;
/// How long an answered effect takes to journal its outcome, with nothing failing, in steps of a second.
const SECONDS_TO_AN_OUTCOME: u64 = 120;
const ONE_SECOND_MS: u64 = 1_000;
/// What a commit's move may write under these statements: nothing but the payment it asks for.
const PAYS: &str = "pay_keyed";

/// An agent may ask to pay, and no statement names what the answer runs.
fn only_paying() -> App {
    let all = app();
    let policy = Policy {
        groups: vec![],
        roles: vec![],
        statements: vec![Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::AgentForPerson),
            what: What::Moves {
                record: RecordRef(name("Payment")),
                actions: vec![ActionRef(name(PAYS))],
            },
            condition: None,
        }],
    };
    App { policy, ..all }
}

#[derive(Debug)]
struct OnlyPaying;
impl MoveTable for OnlyPaying {
    fn table() -> TransitionTable {
        TransitionTable::new(only_paying())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-only-paying".to_owned(),
            control_position: 1,
        }
    }
}
type Node = MachineFrom<OnlyPaying>;

fn paying(record: &str, key: &str) -> Result<Vec<u8>, String> {
    let request = MoveRequest {
        set: name("Payment"),
        action: name(PAYS),
        record: OpaqueId::new(record.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().map_err(|why| format!("a move has no form: {why:?}"))
}

/// The rule of the run, on every view of every log, and how each effect's outcome went.
#[derive(Debug, Default)]
struct Rule {
    next: u64,
    working: bool,
    unread: BTreeSet<(u64, String)>,
    answered: BTreeSet<String>,
    refused_answers: BTreeSet<String>,
    /// What the script asked, and what that came to. A node's own work asks its actors things too.
    asked: Vec<u8>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}

impl Rule {
    fn hold_log(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row does not read: {why:?}", node.id()))?;
            let (action, at) = (commit.action.as_str(), commit.position);
            if action != PAYS && !commit.written.is_empty() {
                return Err(format!(
                    "{actor} on node {} at position {at}: {action} wrote a record, and no statement permits it",
                    node.id()
                ));
            }
            let outcome = commit.effect_entries().into_iter().find_map(|entry| match entry {
                EffectEntry::Outcome { outcome, .. } => Some(outcome),
                _ => None,
            });
            if outcome == Some(EffectOutcome::Answered) {
                self.answered.insert(actor.to_owned());
                if commit.refused.is_some() {
                    self.refused_answers.insert(actor.to_owned());
                }
            }
        }
        Ok(true)
    }
}

impl Scenario for Rule {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working || self.next >= MOST_PAYMENTS || rng.choose(4) != 0 {
            return None;
        }
        self.next += 1;
        let record = format!("paying-{}", self.next);
        let body = paying(&record, &format!("key-{}", self.next)).ok()?;
        Some(Request { actor: record, body })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { body, reply, .. } if *body == self.asked => self.reply = Some(reply.clone()),
            Event::NotAnswered { body, error, .. } if *body == self.asked => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && self.hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

fn failed(sim: &Sim<Node>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

fn script(sim: &mut Sim<Node>, rule: &mut Rule, seed: u64) -> Result<(), Failure> {
    const RECORD: &str = "paying-script";
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    let body = paying(RECORD, "key-script").map_err(|why| failed(sim, seed, why))?;
    rule.asked.clone_from(&body);
    sim.send(1, RECORD, &body, rule)?;
    sim.drive(rule, |_| true, |_| false)?;
    if rule.reply.is_none() {
        sim.pass(ONE_SECOND_MS.saturating_mul(SECONDS_TO_AN_OUTCOME), &up, rule)?;
    }
    if !matches!(
        rule.reply.as_deref().map(MoveReply::from_bytes),
        Some(Ok(MoveReply::Applied { .. }))
    ) {
        return Err(failed(
            sim,
            seed,
            format!(
                "an agent may pay, and it answered {:?} and {:?}",
                rule.reply, rule.not_answered
            ),
        ));
    }
    let mut waited = 0;
    while !rule.answered.contains(RECORD) && waited < SECONDS_TO_AN_OUTCOME {
        sim.pass(ONE_SECOND_MS, &up, rule)?;
        waited += 1;
    }
    if !rule.refused_answers.contains(RECORD) {
        return Err(failed(
            sim,
            seed,
            format!("the far side answered {RECORD}, and no view of its log holds that answer's refusal"),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let outside = Outside::new(seed);
    outside.name(HOST_OF_KEYED, vec![vec![address_of(KEYED)]]);
    outside.turns(address_of(KEYED), &charge_target(), vec![Turn::Answer(done_answer())]);
    outside.end_seeded_faults();
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        seam: true,
        outside: Some(OutsideWork {
            world: outside.clone(),
            doors: doors(),
        }),
        ..Options::default()
    };
    let mut rule = Rule::default();
    let mut sim = match Sim::<Node>::start(seed, options, &mut rule) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut rule, seed).and_then(|()| {
        rule.working = true;
        sim.run(&mut rule)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
