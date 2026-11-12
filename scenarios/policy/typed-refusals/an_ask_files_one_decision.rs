//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! Only a caller's own ask files a pending decision, and the app's control actor holds it, so at most one waits for a
//! caller, an action and a record. A refusal files none, of a move or of a read. An ask that finds one waiting gets its
//! id, on any later holder too. An ask on another record, another action or by another caller is another decision, and a
//! caller with no one an answer could reach may not ask. Under every fault `Options::default` draws on its three nodes,
//! recovery included, on every view of the control actor's log, no two decisions wait for one caller, action and
//! record, and each id an ask heard names that decision for good.
use std::collections::BTreeMap;

use super::desk::{BOB, CAROL, TICKET, anonymous, app, id, name, person};
use crate::Ending;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{CommitRecord, MoveRequest, Serving};
use temper_kernel::control::{
    CONTROL_ACTOR, ControlRefusal, ControlReply, ControlRequest, PendingDecision, pending_decisions,
};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{CallEnded, ReadRequest, heard_refusal};
use temper_kernel::refusal::Asked;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_kernel::start::Holding;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

/// The node a script asks from while it is up, so the scripted part's actors are held there.
const NODE: u64 = 1;
const STEPS_UNDER_FAULTS: usize = 2_000;
const PAST_ANY_LEASE_MS: u64 = 25_000;
const MOST_TRIES: u64 = 10;
/// What a decision is waiting on, in a form a map can hold.
type Waiting = (String, String, String);

/// The name the runtime holds an actor of the app under.
fn actor_of(actor: &str) -> String {
    format!("t{:032x}-a{:032x}-{actor}", 7_u128, 1_u128)
}

fn control() -> String {
    actor_of(CONTROL_ACTOR)
}

fn held() -> HeldBundle {
    let serving = Serving {
        bundle: "bundle-of-tickets".to_owned(),
        control_position: 0,
    };
    HeldBundle::of(app(), serving)
}

/// Every fault the seed's run draws by default, on three nodes, as `scenarios/kernel/commit-core/orders.rs` runs.
fn options() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        apps: vec![(control(), held())],
        ..Options::default()
    }
}

fn waiting_on(decision: &PendingDecision) -> Waiting {
    (
        decision.caller.id().as_str().to_owned(),
        format!("{:?}", decision.asked),
        decision.record.as_str().to_owned(),
    )
}

fn asking(asked: &Asked, record: &OpaqueId, caller: &Principal) -> Vec<u8> {
    control_body(&ControlRequest::AskDecision {
        asked: asked.clone(),
        record: record.clone(),
        principal: caller.clone(),
    })
}

fn control_body(request: &ControlRequest) -> Vec<u8> {
    request.to_bytes().expect("a control request has a form")
}

fn logged(rows: &[(Vec<u8>, Vec<u8>)]) -> Result<Vec<CommitRecord>, String> {
    let read = |(_, row): &(Vec<u8>, Vec<u8>)| {
        CommitRecord::from_row(row).map_err(|why| format!("a row of the control log does not read: {why:?}"))
    };
    rows.iter().map(read).collect()
}

/// What every run here holds, on every transition, and what a seed draws under faults.
#[derive(Debug, Default)]
struct Decisions {
    ended: Option<Event>,
    /// Each id an ask heard, by what it asked.
    heard: BTreeMap<Vec<u8>, u64>,
    load: Vec<Vec<u8>>,
}

impl Scenario for Decisions {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let body = self.load.get(rng.choose(self.load.len().max(1)))?.clone();
        Some(Request { actor: control(), body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { actor, body, reply, .. } = event
            && *actor == control()
            && let Ok(ControlReply::DecisionWaits { decision }) = ControlReply::from_bytes(reply)
            && let Some(first) = self.heard.insert(body.clone(), decision)
            && first != decision
        {
            return Err(format!("one ask heard decision {first} and then decision {decision}"));
        }
        if matches!(event, Event::Answered { .. } | Event::NotAnswered { .. }) {
            self.ended = Some(event.clone());
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        let Some(rows) = node.rows(&control(), LOG_PREFIX)? else {
            return Ok(());
        };
        let mut seen = BTreeMap::new();
        for decision in pending_decisions(&logged(&rows)?) {
            if let Some(other) = seen.insert(waiting_on(&decision), decision.id) {
                return Err(format!(
                    "decisions {other} and {} both wait for one caller, action and record",
                    decision.id
                ));
            }
        }
        Ok(())
    }
}

struct Run {
    sim: Sim<ServedMachine>,
    decisions: Decisions,
    seed: u64,
}

impl Run {
    fn fail<V>(&self, message: impl Into<String>) -> Result<V, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    /// The nodes up now.
    fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// The node a call goes from: the script's own while it is up, or else the first that is.
    fn asking_node(&self) -> Result<u64, Failure> {
        let up = self.up();
        match up.first() {
            _ if up.contains(&NODE) => Ok(NODE),
            Some(node) => Ok(*node),
            None => self.fail("no node is up to ask from"),
        }
    }

    /// One call, asked again if a restart gets in its way, with what ended it.
    fn answer(&mut self, actor: &str, body: &[u8]) -> Result<Vec<u8>, Failure> {
        for _ in 0..MOST_TRIES {
            self.decisions.ended = None;
            let from = self.asking_node()?;
            self.sim.send(from, actor, body, &mut self.decisions)?;
            self.sim.drive(&mut self.decisions, |_| true, |_| false)?;
            if self.decisions.ended.is_none() {
                let up = self.up();
                self.sim.pass(PAST_ANY_LEASE_MS, &up, &mut self.decisions)?;
            }
            if let Some(Event::Answered { reply, .. }) = self.decisions.ended.take() {
                return Ok(reply);
            }
        }
        self.fail(format!("{actor} was asked {MOST_TRIES} times and never answered"))
    }

    fn ask(&mut self, asked: &Asked, record: &OpaqueId, caller: &Principal) -> Result<ControlReply, Failure> {
        let reply = self.answer(&control(), &asking(asked, record, caller))?;
        ControlReply::from_bytes(&reply).or_else(|why| self.fail(format!("a control reply does not read: {why:?}")))
    }

    fn files(&mut self, asked: &Asked, record: &OpaqueId, caller: &Principal) -> Result<u64, Failure> {
        match self.ask(asked, record, caller)? {
            ControlReply::DecisionWaits { decision } => Ok(decision),
            other => self.fail(format!(
                "{} asking must file a decision, and it answered {other:?}",
                caller.id().as_str()
            )),
        }
    }

    /// The control actor's log as its holder has it, which a script reads right after asking it something: the node
    /// that serves it under the epoch its owner record names.
    fn log(&self) -> Result<Vec<CommitRecord>, Failure> {
        let world = self.sim.world();
        let owner = world.owner_epoch(&control());
        let holds = |node: &NodeView<'_>| {
            node.actor_reports().iter().any(|report| {
                report.actor == control()
                    && matches!(report.holding, Holding::Serving { epoch } if Some(epoch) == owner)
            })
        };
        let view = world.nodes().into_iter().find(holds);
        // Unloaded since it answered: its log is on the disk of the node it last served from, the script's own.
        let view = view.or_else(|| world.nodes().into_iter().find(|node| node.id() == NODE));
        let rows = view.map(|node| node.rows(&control(), LOG_PREFIX));
        let Some(Ok(Some(rows))) = rows else {
            return self.fail(format!("the node has no control log to read: {rows:?}"));
        };
        logged(&rows).or_else(|why| self.fail(why))
    }

    fn decisions_filed(&self) -> Result<Vec<PendingDecision>, Failure> {
        Ok(pending_decisions(&self.log()?))
    }

    fn refusals_file_nothing(&mut self) -> Result<(), Failure> {
        self.answer(&control(), &control_body(&ControlRequest::Pointer))?;
        let ticket = actor_of("t1");
        let refused_move = MoveRequest {
            set: name(TICKET),
            action: name("Hold"),
            record: id(&ticket),
            input: vec![],
            principal: person(CAROL),
            key: "refused".to_owned(),
            trace_context: vec![],
            platform_positions: vec![],
        };
        let body = refused_move.to_bytes().expect("a move has a form");
        let reply = self.answer(&ticket, &body)?;
        if heard_refusal(CallEnded::Replied(&reply)).is_none() {
            return self.fail(format!("{CAROL} may not Hold {ticket}, and was not told a refusal"));
        }
        let read = ReadRequest {
            record: name(TICKET),
            id: id(&ticket),
            principal: person(CAROL),
        };
        let body = read.to_bytes().expect("a read has a form");
        let reply = self.answer(&ticket, &body)?;
        if heard_refusal(CallEnded::Replied(&reply)).is_none() {
            return self.fail(format!("{CAROL} may not read {ticket}, and was not told a refusal"));
        }
        self.answer(&control(), &control_body(&ControlRequest::Pointer))?;
        let filed = self.decisions_filed()?;
        if !filed.is_empty() {
            return self.fail(format!("nothing asked, and these decisions wait: {filed:?}"));
        }
        Ok(())
    }

    fn one_waits_for_each(&mut self) -> Result<(), Failure> {
        let (carol, bob) = (person(CAROL), person(BOB));
        let hold = Asked::Move { action: name("Hold") };
        let close = Asked::Move { action: name("Close") };
        let read = Asked::Read { record: name(TICKET) };
        let (t1, t2) = (id("t1"), id("t2"));
        let first = self.files(&hold, &t1, &carol)?;
        if self.files(&hold, &t1, &carol)? != first {
            return self.fail("an ask that found a decision waiting filed another");
        }
        let others = [
            self.files(&hold, &t2, &carol)?,
            self.files(&close, &t1, &carol)?,
            self.files(&hold, &t1, &bob)?,
            self.files(&read, &t1, &carol)?,
        ];
        let mut ids = vec![first];
        for other in others {
            if ids.contains(&other) {
                return self.fail(format!("two different asks heard one decision, {other}"));
            }
            ids.push(other);
        }
        let filed = self.decisions_filed()?;
        let found = filed.iter().find(|decision| decision.id == first);
        let right = found.is_some_and(|one| one.caller == carol && one.asked == hold && one.record == t1);
        if filed.len() != ids.len() || !right {
            return self.fail(format!("{} asks that differ left these: {filed:?}", ids.len()));
        }
        Ok(())
    }

    fn who_may_not_ask(&mut self) -> Result<(), Failure> {
        let before = self.decisions_filed()?.len();
        let hold = Asked::Move { action: name("Hold") };
        let an_app = Principal::verified(CallerKind::App, id("another-app"), None);
        for caller in [anonymous(), an_app] {
            let told = self.ask(&hold, &id("t1"), &caller)?;
            if !matches!(
                told,
                ControlReply::Refused {
                    reason: ControlRefusal::Caller
                }
            ) {
                return self.fail(format!("{} may not ask, and it heard {told:?}", caller.id().as_str()));
            }
        }
        if self.decisions_filed()?.len() != before {
            return self.fail("an ask that was refused filed a decision");
        }
        Ok(())
    }

    fn under_faults(&mut self) -> Result<(), Failure> {
        let (hold, t) = (Asked::Move { action: name("Hold") }, [id("t3"), id("t4")]);
        for record in &t {
            for caller in [person(CAROL), person(BOB)] {
                self.decisions.load.push(asking(&hold, record, &caller));
            }
        }
        self.sim.run(&mut self.decisions)?;
        self.sim.quiet(&mut self.decisions)?;
        self.decisions.load.clear();
        let heard = self.decisions.heard.clone();
        for (body, decision) in &heard {
            let decision = *decision;
            let reply = self.answer(&control(), body)?;
            match ControlReply::from_bytes(&reply) {
                Ok(ControlReply::DecisionWaits { decision: again }) if again == decision => {}
                other => {
                    return self.fail(format!(
                        "an ask heard decision {decision}, and asked again it heard {other:?}"
                    ));
                }
            }
        }
        let filed = self.decisions_filed()?;
        match heard
            .values()
            .find(|decision| !filed.iter().any(|one| one.id == **decision))
        {
            Some(lost) => self.fail(format!("an ask heard decision {lost}, and the log lost it")),
            None => Ok(()),
        }
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.refusals_file_nothing()?;
    run.one_waits_for_each()?;
    run.who_may_not_ask()?;
    run.under_faults()
}

pub fn run(seed: u64) -> Ending {
    let mut decisions = Decisions::default();
    let sim = match Sim::<ServedMachine>::start(seed, options(), &mut decisions) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Run { sim, decisions, seed };
    match script(&mut run) {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
