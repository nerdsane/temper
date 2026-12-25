//! Each record arms its own timer (S-WORK-01: "fire action A on record R at time T"), so records of one actor that arm
//! a timer of the same name each have it fire. Four bells of one tower, a child type whose actor is its tower's
//! (S-COMMIT-04), are armed one after another, each a second after the last one's arming was answered, each with the
//! bell's `toll`, and the tolls come due, all under the seed's faults (C-09): an arming told no answer, or not applied,
//! is asked again under its key, of whichever node the schedule draws. What counts is the tower's log as the bucket's
//! files rebuild it, by temperd's own reader (`World::rebuilt_rows`), read each time a holder's check lets the tower's
//! outcomes go and once more at the end, each commit as the last read that held it showed it; never a node's live
//! commits: a holder a takeover replaced can commit a toll that no ownership check confirms, and that toll never took
//! effect. Once that log holds every bell's toll, the run goes on under the faults for `SETTLE_MS` more, so that a toll
//! fired again would reach it too; a run whose log does not hold them all goes on under the faults until `AFTER_MS`
//! after the last arming. Then the faults end (`Sim::quiet`), and the run goes on until that log holds every toll and
//! `SETTLE_MS` more have passed, or `QUIET_MS` have: a bell armed under the faults tolls once they end (liveness, its
//! row in checks/dst-guards/fault-free.txt). The run then holds that log to each bell's `toll` having fired exactly
//! once, on that bell, in any order: two bells' tolls due a second apart may commit in either order, since each fires
//! on its own. An actor that keeps its armings by timer name alone keeps only the last bell's, and the first three
//! never ring.
//!
//! check = "each_record_s_timer_fires_beside_its_siblings"
//! covers = ["S-WORK-01"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::chain::chain_head;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, FaultKind, Options, Request, Rows, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

/// The tower whose bells are armed, and each bell's own part, in the order they are armed.
const TOWER: &str = "t";
const BELLS: [&str; 4] = ["a", "b", "c", "d"];
/// The timer each bell arms, whose fire rings it.
const TOLL: &str = "toll";
/// How long after its arming a bell's toll is due.
const DUE_IN_MS: u64 = 30_000;
const TICK_MS: u64 = 1_000;
/// How long the run goes on once the log in the bucket holds every toll, so that a toll fired again comes before its
/// end.
const SETTLE_MS: u64 = 60_000;
/// How long after the last arming the run ends whatever the log in the bucket holds: forty times a toll's due time.
const AFTER_MS: u64 = DUE_IN_MS * 40;
/// How long after the faults end the run ends whatever the log in the bucket holds: ten times a toll's due time.
const QUIET_MS: u64 = DUE_IN_MS * 10;
/// An arming whose end no one has heard this long after it was asked is asked again, under its key.
const ASK_AGAIN_MS: u64 = 30_000;
/// How many times one bell's arming is asked before the run gives up on it.
const ARM_ASKS: usize = 40;
/// The most transitions of the seed's schedule the run takes: a bound on a run whose clock stops, never its end.
const MOST_STEPS: usize = 100_000;
const NODES: [u64; 3] = [1, 2, 3];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's app is a name")
}

fn status_field(statuses: &[&str]) -> Field {
    Field {
        name: name("status"),
        ty: Type::Sum(statuses.iter().map(|s| (name(s), None)).collect()),
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record(set: &str, statuses: &[&str], parent: Option<&str>) -> Record {
    Record {
        name: name(set),
        fields: vec![status_field(statuses)],
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn belfry_app() -> App {
    let set_status = |variant: &str| {
        vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Variant {
                name: name(variant),
                payload: None,
            },
        }]
    };
    let actions = vec![
        Action {
            name: name("Arm"),
            record: name("Bell"),
            sources: Sources::Absent,
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: set_status("Armed"),
            follow_ons: vec![FollowOn::ArmTimer {
                timer: name(TOLL),
                input: Default::default(),
            }],
            published: false,
            sentence: None,
        },
        Action {
            name: name("Ring"),
            record: name("Bell"),
            sources: Sources::Statuses(vec![name("Armed")]),
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: set_status("Rung"),
            follow_ons: vec![],
            published: false,
            sentence: None,
        },
    ];
    App {
        records: vec![
            record("Tower", &["Standing"], None),
            record("Bell", &["Armed", "Rung"], Some("Tower")),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![Statement {
                decision: Decision::Permit,
                who: Who::Caller(CallerKind::AgentForPerson),
                what: What::Moves {
                    record: RecordRef(name("Bell")),
                    actions: actions.iter().map(|a| ActionRef(a.name.clone())).collect(),
                },
                condition: None,
            }],
        },
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name(TOLL),
            record: name("Bell"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(i128::from(DUE_IN_MS)))),
            },
            fires: name("Ring"),
        }],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct BelfryFixture;
impl MoveTable for BelfryFixture {
    fn table() -> TransitionTable {
        TransitionTable::new(belfry_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-belfry".to_owned(),
            control_position: 1,
        }
    }
}
type BelfryMachine = MachineFrom<BelfryFixture>;

fn bell_id(bell: &str) -> OpaqueId {
    OpaqueId::of_child(&OpaqueId::new(TOWER.to_owned()), bell)
}

fn arm_move(bell: &str) -> Vec<u8> {
    MoveRequest {
        set: name("Bell"),
        action: name("Arm"),
        record: bell_id(bell),
        input: vec![],
        principal: Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new("agent-1".to_owned()),
            Some(OpaqueId::new("person-1".to_owned())),
        ),
        key: format!("arm-{bell}"),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
    .expect("an arming request encodes")
}

/// A toll a node committed, as its run's report said, and what was heard of its run's end.
struct LiveToll {
    node: u64,
    position: u64,
    bell: String,
    /// The commit's row, which tells it from another commit at the same position.
    row: Vec<u8>,
    /// Whether the bucket's owner record had moved past its holder when its run ended (`Event::Finished`), once heard.
    replaced: Option<bool>,
}

#[derive(Default)]
struct Watch {
    tower: String,
    /// The run's clock, as the last transition left it.
    now_ms: u64,
    /// The bell being armed, by its place in `BELLS`, when on the run's clock its arming is next asked, and how many
    /// times it has been asked.
    arming: usize,
    ask_at_ms: u64,
    asks: usize,
    /// When the last bell's arming was answered, and the bell the run gave up arming, if it did.
    all_armed_at: Option<u64>,
    gave_up: Option<String>,
    /// When the log in the bucket, read as a holder's check let the tower's outcomes go, first held every bell's toll.
    complete_at: Option<u64>,
    /// When the faults ended, once they have: from then on no arming is asked.
    quiet_at: Option<u64>,
    /// The tower's log as the bucket's files rebuilt it, each commit by its position as the last read that held it
    /// showed it, with its row.
    stored: BTreeMap<u64, (Vec<u8>, CommitRecord)>,
    /// Every commit row of the tower some node made, by its position, each once.
    made: BTreeMap<u64, Vec<Vec<u8>>>,
    /// The highest position below what the log in the bucket holds that neither a read nor the chain could fill.
    gap: Option<u64>,
    /// Each toll a node committed, in the order the commits were heard.
    live: Vec<LiveToll>,
}

impl Watch {
    fn new(tower: String) -> Self {
        Self {
            tower,
            ..Self::default()
        }
    }

    /// The log in the bucket, as read so far, holds every bell's toll.
    fn holds_all(&self) -> bool {
        let mut rung = self.rung();
        rung.sort();
        rung.dedup();
        rung.len() == BELLS.len()
    }

    /// Each bell whose toll fired, in the order the tower's log in the bucket journals the fires.
    fn rung(&self) -> Vec<String> {
        let tolls = self
            .stored
            .values()
            .filter(|(_, commit)| commit.fired.as_ref().map(Name::as_str) == Some(TOLL));
        tolls
            .flat_map(|(_, commit)| commit.written.iter().map(|written| written.id.as_str().to_owned()))
            .collect()
    }

    /// The tower's log as the bucket's files rebuild it now, by temperd's own reader, each commit there taking its
    /// position's place in what was read before. A checkpoint takes every commit before it out of the log, in its own
    /// transaction (`checkpoint_due_at`, S-LOG-10), so the log is read each time a holder's check lets the tower's
    /// outcomes go, which only a holder the owner record still names gets to, and once more at the end; and a commit
    /// that no read held, as one a checkpoint released with it took out, is the one some node committed at its
    /// position whose chain head the commit after it in the log names (S-LOG-07), so no commit stands in it that the
    /// log does not rest on.
    fn read_the_bucket(&mut self, rows: Rows) -> Result<(), String> {
        let rows = rows.map_err(|why| format!("{}'s files did not rebuild: {why}", self.tower))?;
        for (key, row) in rows.unwrap_or_default() {
            if !key.starts_with(LOG_PREFIX) {
                continue;
            }
            let commit = CommitRecord::from_row(&row)
                .map_err(|why| format!("a row of {}'s log in the bucket reads as {why:?}", self.tower))?;
            self.stored.insert(commit.position, (row, commit));
        }
        let mut position = self.stored.keys().next_back().copied().unwrap_or(0);
        while let Some(below) = position.checked_sub(1) {
            if !self.stored.contains_key(&below) {
                let Some((_, next)) = self.stored.get(&position) else {
                    break;
                };
                let rows = self.made.get(&below).into_iter().flatten();
                let follows = |row: &&Vec<u8>| {
                    CommitRecord::from_row(row)
                        .is_ok_and(|made| chain_head(&made.previous_hash, row) == next.previous_hash)
                };
                let Some(row) = rows.into_iter().find(follows).cloned() else {
                    self.gap = Some(below);
                    break;
                };
                let commit = CommitRecord::from_row(&row)
                    .map_err(|why| format!("a commit of {} at {below} reads as {why:?}", self.tower))?;
                self.stored.insert(below, (row, commit));
            }
            position = below;
        }
        Ok(())
    }

    /// An arming's call ended: its bell is armed if it was applied or replayed, and the next arming, or this one again,
    /// is asked a second later.
    fn arming_ended(&mut self, body: &[u8], reply: Option<&[u8]>) {
        let Some(bell) = BELLS.get(self.arming) else {
            return;
        };
        if body != arm_move(bell).as_slice() {
            return;
        }
        let reply = reply.map(MoveReply::from_bytes);
        let armed = matches!(reply, Some(Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })));
        self.ask_at_ms = self.now_ms.saturating_add(TICK_MS);
        if armed {
            self.arming += 1;
            self.asks = 0;
            if self.arming == BELLS.len() {
                self.all_armed_at = Some(self.now_ms);
            }
        }
    }

    /// A commit of the tower a node made: its row, which may fill a position of the log in the bucket that a checkpoint
    /// took out before any read, and each toll in it, for the run's note.
    fn committed(&mut self, node: u64, made: &[(Vec<u8>, Vec<u8>)]) {
        for (key, row) in made {
            if !key.starts_with(LOG_PREFIX) {
                continue;
            }
            let Ok(commit) = CommitRecord::from_row(row) else {
                continue;
            };
            let made = self.made.entry(commit.position).or_default();
            if !made.contains(row) {
                made.push(row.clone());
            }
            if commit.fired.as_ref().map(Name::as_str) != Some(TOLL) {
                continue;
            }
            for written in &commit.written {
                self.live.push(LiveToll {
                    node,
                    position: commit.position,
                    bell: written.id.as_str().to_owned(),
                    row: row.clone(),
                    replaced: None,
                });
            }
        }
    }

    /// What the run saw of its tolls, for whoever reads why it passed or failed: how many takeovers the seed drew, each
    /// toll a node committed and whether the log in the bucket kept that very commit, and the tolls that log holds.
    fn note(&self, seed: u64, takeovers: u64) {
        let live: Vec<String> = self
            .live
            .iter()
            .map(|toll| {
                let replaced = match toll.replaced {
                    Some(true) => ", its holder replaced as its run ended",
                    Some(false) => "",
                    None => ", its run's end unheard",
                };
                let kept = self.stored.get(&toll.position).is_some_and(|(row, _)| *row == toll.row);
                let kept = if kept { "kept" } else { "not in the log in the bucket" };
                format!(
                    "{} at {} on node {}{replaced}, {kept}",
                    toll.bell, toll.position, toll.node
                )
            })
            .collect();
        eprintln!(
            "note: seed {seed}: {takeovers} takeovers drawn; the faults ended at {:?}s, the run at {}s, the log in the \
             bucket holding all at {:?}s; a commit below it that no read held and no chain filled: {:?}; tolls \
             committed: {}; the log's tolls: {:?}",
            self.quiet_at.map(|at| at / 1_000),
            self.now_ms / 1_000,
            self.complete_at.map(|at| at / 1_000),
            self.gap,
            live.join("; "),
            self.rung()
        );
    }
}

impl Scenario for Watch {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        let bell = BELLS.get(self.arming)?;
        if self.gave_up.is_some() || self.quiet_at.is_some() || self.now_ms < self.ask_at_ms {
            return None;
        }
        if self.asks == ARM_ASKS {
            self.gave_up = Some(bell_id(bell).as_str().to_owned());
            return None;
        }
        self.asks += 1;
        self.ask_at_ms = self.now_ms.saturating_add(ASK_AGAIN_MS);
        Some(Request {
            actor: self.tower.clone(),
            body: arm_move(bell),
        })
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        match event {
            Event::Answered { body, reply, .. } => self.arming_ended(body, Some(reply.as_slice())),
            Event::NotAnswered { body, .. } => self.arming_ended(body, None),
            Event::Committed { node, actor, made, .. } if *actor == self.tower => self.committed(*node, made),
            Event::Finished {
                node, actor, replaced, ..
            } if *actor == self.tower => {
                let unheard = self
                    .live
                    .iter_mut()
                    .filter(|toll| toll.node == *node && toll.replaced.is_none());
                for toll in unheard {
                    toll.replaced = Some(*replaced);
                }
            }
            // A holder's check let the tower's outcomes go, so what they rest on is in the bucket.
            Event::Released { actor, .. } if *actor == self.tower => {
                // A read that fails here fails at the end too, where it is judged.
                let read = self.read_the_bucket(world.rebuilt_rows(&self.tower));
                if read.is_ok() && self.complete_at.is_none() && self.holds_all() {
                    self.complete_at = Some(self.now_ms);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.now_ms = world.elapsed_ms();
        Ok(())
    }

    fn done(&self, world: &World<'_>) -> bool {
        let now = world.elapsed_ms();
        let settled = self.complete_at.is_some_and(|at| now >= at.saturating_add(SETTLE_MS));
        match self.quiet_at {
            Some(at) => settled || now >= at.saturating_add(QUIET_MS),
            None => {
                self.gave_up.is_some()
                    || settled
                    || self.all_armed_at.is_some_and(|at| now >= at.saturating_add(AFTER_MS))
            }
        }
    }
}

pub fn each_record_s_timer_fires_beside_its_siblings(seed: u64) -> Ending {
    let options = Options {
        nodes: NODES.to_vec(),
        ..Options::default()
    };
    ended(rung_out(seed, options))
}

fn ended(judged: Result<String, Failure>) -> Ending {
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn failed(sim: &Sim<BelfryMachine>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// The four bells armed and rung under the seed's faults, then the faults' end and a quiet tail, judged on the tolls
/// the tower's log in the bucket holds. The run's trace, or how it failed.
fn rung_out(seed: u64, options: Options) -> Result<String, Failure> {
    let tower = actor_name_of(&belfry_app(), &name("Bell"), &bell_id(BELLS[0]));
    let mut watch = Watch::new(tower);
    let mut sim = Sim::<BelfryMachine>::start(seed, options, &mut watch)?;
    sim.run_for(MOST_STEPS, &mut watch)?;
    let unarmed = watch.gave_up.clone().or_else(|| {
        let bell = BELLS.get(watch.arming)?;
        Some(bell_id(bell).as_str().to_owned())
    });
    if let Some(bell) = unarmed {
        let message = format!("could not arm {bell} in {ARM_ASKS} asks under the seed's faults: nothing tested");
        return Err(failed(&sim, seed, message));
    }
    watch.quiet_at = Some(sim.world().elapsed_ms());
    sim.quiet(&mut watch)?;
    sim.run_for(MOST_STEPS, &mut watch)?;
    let read = watch.read_the_bucket(sim.world().rebuilt_rows(&watch.tower));
    let takeovers = sim.fired().get(&FaultKind::Takeover).copied().unwrap_or(0);
    watch.note(seed, takeovers);
    read.map_err(|why| failed(&sim, seed, why))?;
    let mut armed: Vec<String> = BELLS.iter().map(|bell| bell_id(bell).as_str().to_owned()).collect();
    armed.sort();
    let rung = watch.rung();
    let mut each = rung.clone();
    each.sort();
    if each != armed {
        return Err(failed(
            &sim,
            seed,
            format!(
                "four bells of tower {TOWER} each armed {TOLL} under the seed's faults, {armed:?}, and once they ended \
                 the tolls the tower's log in the bucket holds were {rung:?}: S-WORK-01, a timer fires once on the \
                 record that armed it, beside a sibling's of the same name"
            ),
        ));
    }
    Ok(sim.trace_hash())
}
