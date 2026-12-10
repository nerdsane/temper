//! A wait at the size cap belongs to the commit its actor stood at when its run failed there
//! (t-v2-f1-fix-forward, L3; focus, a Forum post). An actor whose run fails at its database's size cap
//! refuses its callers while it waits, until a commit writes. If its storage then fails before its newest commits are
//! stored, its next claim restores an earlier commit. The failure belongs to commits the actor no longer has, so the
//! restore ends its waits. A node that compares each later write with the commit from before the restore leaves the
//! actor waiting through writes that did commit: failed at 40, restored at 35, and the write at 36 ends nothing.
//!
//! One node under the seed's own faults, at their own rates, with its nodes under the small-cap profile
//! (`Caps::Small`), as a short run fills an actor of 4 MiB. Piles fill the actor until it refuses an ask at its cap:
//! room is left for small writes and not for one more pile. Then each round sends four bursts, each of small writes and
//! a pile together, and asks every 100 ms until its wait has shown and ended. The seed's faults alone decide whether
//! storage fails while a burst's newest writes are not stored yet, and what its restore brings back.
//!
//! What the run reads is what a caller is told, the failed runs the node reports, the commit its database stands at
//! (`NodeView::commit_now`) and the restores. It reads nothing of the kernel's wait:
//! - **The failure's commit** is where the actor stood at its newest failed run. The wait is known to be in force once
//!   an ask is refused at the cap with the actor still at that commit. A higher commit in the same process ends it, as
//!   does a new process.
//! - **The case** is a restore, in that process, to a commit before the failure's, while its wait was in force.
//! - **The rule:** no ask sent after that restore is refused at the cap until a run fails again. A refusal told while a
//!   run is open is judged once that run ends, as a failure of that run would allow it.
//! - **Tested** is when, after such a restore and with no failure since, a write committed at or before the failure's
//!   commit, then a read was answered, and then a later ask ended some other way than a refusal. The read writes
//!   nothing, so it would start another wait if the old one was still kept.
//!
//! A storage failure after the restore ends what is judged, as a run it took may have failed too, and a refusal still
//! waiting on that run's end is then not judged. A run that tests no restore says "nothing tested" and fails, with what
//! it reached.
//!
//! check = "a_restore_to_before_a_size_cap_failure_ends_its_waits"
//! covers = ["S-LOG-10"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::Caps;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Text, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Event, Failure, FaultKind, Options, Scenario, SendError, Sim, World};
use temper_step::TransitionTable;

use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_restore_to_before_a_size_cap_failure_ends_its_waits",
    run: a_restore_to_before_a_size_cap_failure_ends_its_waits,
}];

type M = MachineFrom<Fixture>;

/// Fields of a pile, each set from one input, so one move of one message commits that many times its bytes.
const COPIES: usize = 16;
/// Bytes of a pile's input, under what one message may carry in the small-cap profile.
const BIG: usize = 60_000;
/// Bytes of a small write.
const SMALL: usize = 20;
/// Piles an actor under the small-cap profile can't hold.
const PILES: usize = 12;
/// How long one ask, sent again after each other end, is tried for.
const SETTLES_WITHIN_MS: u64 = 900_000;
/// How long a caller waits for its ask's end before it goes on.
const PATIENCE_MS: u64 = 90_000;
/// Small writes sent in one go with the pile that fails.
const TOGETHER: usize = 5;
/// Bursts in each round: each sends its small writes and pile together, then asks until its wait has shown and ended.
/// A restore to before a failure needs a storage failure while the burst's newest commits are not stored yet, so a
/// round makes as many of those moments as its waits allow.
const BURSTS: usize = 4;
/// Asks after each burst's pile for its wait to show and then end, and the time between them: 10 s in all.
const ASKS: usize = 100;
const ASK_EVERY_MS: u64 = 100;
/// How likely a disk error on a capture or a checkpoint is, against the scheduler's ordinary moves, which weigh 10,000:
/// ten times its usual 30 at the seed's lowest rate of three. Only such a failure, while a burst's newest commits are
/// not stored yet, restores the actor to before its failure at the cap, and at the usual rate one lands in a wait on
/// two seeds of eight (542243a433). This aims the seed's faults at the case and loosens no check: every other kind keeps
/// its rate, and the judge is unchanged (focus, 1 Dec, a Forum post).
const DISK_ERRORS: u32 = 300;
/// How long the rounds go on, and how many tested restores end them sooner.
const ROUNDS_MS: u64 = 1_800_000;
const ENOUGH: usize = 3;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this scenario's app is a name")
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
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

fn record(set: &str, notes: &[String], parent: Option<&str>) -> Record {
    let mut fields = vec![field("status", Type::Sum([(name("Kept"), None)].into_iter().collect()))];
    fields.extend(notes.iter().map(|note| field(note, Type::Text)));
    Record {
        name: name(set),
        fields,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn write(called: &str, set: &str, notes: &[String]) -> Action {
    let set_to = |called: &str, value: Expr| Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    };
    let kept = Expr::Variant {
        name: name("Kept"),
        payload: None,
    };
    let mut effects = vec![set_to("status", kept)];
    effects.extend(notes.iter().map(|note| set_to(note, Expr::Input(name("note")))));
    Action {
        name: name(called),
        record: name(set),
        sources: Sources::Opening(vec![name("Kept")]),
        input: InputSchema {
            keys: vec![InputKey {
                name: name("note"),
                ty: Type::Text,
                source: InputSource::Caller,
            }],
        },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn the_app() -> App {
    let note = vec!["note".to_owned()];
    let copies: Vec<String> = (0..COPIES).map(|at| format!("n{at}")).collect();
    let moves = |set: &str, action: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Moves {
            record: RecordRef(name(set)),
            actions: vec![ActionRef(name(action))],
        },
        condition: None,
    };
    App {
        records: vec![
            record("Shelf", &[], None),
            record("Pile", &copies, Some("Shelf")),
            record("Sheet", &note, Some("Shelf")),
        ],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![moves("Pile", "Stack"), moves("Sheet", "Write")],
        },
        actions: vec![write("Stack", "Pile", &copies), write("Write", "Sheet", &note)],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct Fixture;
impl MoveTable for Fixture {
    fn table() -> TransitionTable {
        TransitionTable::new(the_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-cap-marks".to_owned(),
            control_position: 1,
        }
    }
}

fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn on_the_shelf(own: &str) -> OpaqueId {
    OpaqueId::of_child(&OpaqueId::new("full".to_owned()), own)
}

fn a_move((set, action, own): (&str, &str, &str), key: &str, bytes: usize) -> Vec<u8> {
    MoveRequest {
        set: name(set),
        action: name(action),
        record: on_the_shelf(own),
        input: vec![("note".to_owned(), Value::Text(Text::new(&"n".repeat(bytes))))],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
    .to_bytes()
    .expect("a move encodes")
}

fn a_small_write(key: &str) -> Vec<u8> {
    a_move(("Sheet", "Write", "s"), key, SMALL)
}

fn a_read() -> Vec<u8> {
    ReadRequest {
        record: name("Sheet"),
        id: on_the_shelf("s"),
        principal: the_agent(),
        under: 0,
    }
    .to_bytes()
    .expect("a read encodes")
}

/// How an ask ended, as its caller was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    Applied,
    /// Answered, and no move: a read.
    Answered,
    /// Refused before it ran, as its actor waits at its size cap.
    AtItsCap,
    Other,
}

/// How far the asks after a restore have come towards testing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Restored,
    /// A write committed at or before the failure's commit.
    Wrote,
    /// Then a read was answered.
    Read,
}

/// A restore to before a failure at the cap whose wait was in force, with no run failed since.
#[derive(Clone, Copy, Debug)]
struct Back {
    /// Which of the run's such restores it is.
    nth: usize,
    failed_at: u64,
    restored_at: u64,
    /// The first ask sent after it.
    first: Option<u64>,
    stage: Stage,
}

#[derive(Debug, Default)]
struct Watch {
    full: String,
    told: BTreeMap<u64, Told>,
    boots: u64,
    /// Where the actor's database last stood, in this process and since its newest restore.
    stood: Option<u64>,
    /// Where it stood at its newest failed run, while no later commit and no new process has ended that run's wait.
    failed_at: Option<u64>,
    /// An ask was refused at the cap since that failure, so its wait is in force.
    waits: bool,
    /// A restore ended and where it left the database is not read yet.
    restored: bool,
    back: Option<Back>,
    /// An ask sent after the restore that was refused at its cap, not judged yet.
    refused: Option<u64>,
    /// What the run reached.
    failures: usize,
    refusals: usize,
    store_failures: usize,
    restores: usize,
    restores_in_a_wait: usize,
    backs: usize,
    tested: usize,
    bursts: usize,
}

impl Watch {
    fn reached(&self) -> String {
        format!(
            "{} bursts, {} failed runs, {} refusals at the cap, {} storage failures, {} restores, {} of them in a wait at \
             the cap and {} of those to before its failure's commit, {} tested",
            self.bursts,
            self.failures,
            self.refusals,
            self.store_failures,
            self.restores,
            self.restores_in_a_wait,
            self.backs,
            self.tested
        )
    }

    /// Reads where the one node's database stands, and what that ends or begins.
    fn look(&mut self, world: &World<'_>) {
        let Some(at) = world.nodes().first().and_then(|node| node.commit_now(&self.full)) else {
            return;
        };
        if self.restored {
            self.restored = false;
            self.restores += 1;
            if let Some(failed_at) = self.failed_at.filter(|_| self.waits) {
                self.restores_in_a_wait += 1;
                if at < failed_at {
                    self.backs += 1;
                    self.back = Some(Back {
                        nth: self.backs,
                        failed_at,
                        restored_at: at,
                        first: None,
                        stage: Stage::Restored,
                    });
                    (self.failed_at, self.waits) = (None, false);
                }
            }
        }
        if self.failed_at.is_some_and(|failed_at| at > failed_at) {
            (self.failed_at, self.waits) = (None, false);
        }
        self.stood = Some(at);
    }

    /// Whether this ask was sent after the restore.
    fn sent_after(&self, call: u64) -> bool {
        let first = self.back.and_then(|back| back.first);
        first.is_some_and(|first| call >= first)
    }
}

impl Scenario for Watch {
    fn caps(&self) -> Caps {
        Caps::Small
    }

    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, actor, reply, .. } if *actor == self.full => {
                let applied = matches!(
                    MoveReply::from_bytes(reply),
                    Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
                );
                self.told
                    .insert(*call, if applied { Told::Applied } else { Told::Answered });
            }
            Event::NotAnswered { call, actor, told, .. } if *actor == self.full => {
                // `NeverRan`'s reason has no name outside the runtime, so this reads what it says of itself.
                let at_its_cap =
                    matches!(told, SendError::NeverRan(_)) && format!("{told:?}") == "NeverRan(Refused(AtItsCap))";
                self.told
                    .insert(*call, if at_its_cap { Told::AtItsCap } else { Told::Other });
                if at_its_cap {
                    self.refusals += 1;
                    self.waits |= self.failed_at.is_some() && self.failed_at == self.stood;
                    if self.sent_after(*call) {
                        self.refused.get_or_insert(*call);
                    }
                }
            }
            Event::RolledBack { actor, .. } if *actor == self.full => {
                self.failures += 1;
                (self.back, self.refused) = (None, None);
                self.look(world);
                // A run failing again at one commit leaves the wait it may already be in as it was.
                if self.failed_at != self.stood {
                    (self.failed_at, self.waits) = (self.stood, false);
                }
            }
            Event::Committed { actor, made, .. } if *actor == self.full => {
                self.look(world);
                if let (Some(back), Some(at)) = (&mut self.back, self.stood)
                    && !made.is_empty()
                    && at > back.restored_at
                    && at <= back.failed_at
                {
                    back.stage = back.stage.max(Stage::Wrote);
                }
            }
            Event::StoreFailed { actor, .. } if *actor == self.full => {
                self.store_failures += 1;
                (self.back, self.refused) = (None, None);
            }
            Event::Restored { actor, .. } if *actor == self.full => {
                (self.restored, self.stood) = (true, None);
                self.look(world);
            }
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let nodes = world.nodes();
        let node = nodes.first();
        let boots = node.map_or(0, |node| node.boots());
        if boots != self.boots {
            self.boots = boots;
            (self.failed_at, self.waits) = (None, false);
            (self.stood, self.restored) = (None, false);
            (self.back, self.refused) = (None, None);
        }
        self.look(world);
        let runs = node.is_some_and(|node| node.run_open(&self.full) || node.rebuilding(&self.full));
        if let (Some(call), Some(back)) = (self.refused, self.back)
            && !runs
        {
            return Err(format!(
                "an actor restored to commit {}, before its failure at its size cap at commit {}, refused ask {call} at \
                 its cap at {} ms, with no run failed since the restore (it stands at {:?}, after {:?}); {}",
                back.restored_at,
                back.failed_at,
                world.elapsed_ms(),
                self.stood,
                back.stage,
                self.reached()
            ));
        }
        Ok(())
    }
}

fn now(sim: &Sim<M>) -> u64 {
    sim.world().elapsed_ms()
}

/// Sends this ask, the first after a restore if one came before it. A restore during the send is not before it.
fn send(sim: &mut Sim<M>, watch: &mut Watch, body: &[u8]) -> Result<u64, Failure> {
    let full = watch.full.clone();
    let before = watch.back.map(|back| back.nth);
    let call = sim.send(1, &full, body, watch)?;
    if let Some(back) = &mut watch.back
        && Some(back.nth) == before
    {
        back.first.get_or_insert(call);
    }
    Ok(call)
}

/// Sends this ask and waits for its end. `None` if it has none within the caller's patience.
fn ask(sim: &mut Sim<M>, watch: &mut Watch, body: &[u8]) -> Result<Option<Told>, Failure> {
    let call = send(sim, watch, body)?;
    let until = now(sim) + PATIENCE_MS;
    while !watch.told.contains_key(&call) && now(sim) < until {
        sim.run_for(1, watch)?;
    }
    Ok(watch.told.remove(&call))
}

fn pass(sim: &mut Sim<M>, watch: &mut Watch, ms: u64) -> Result<(), Failure> {
    let until = now(sim) + ms;
    while now(sim) < until {
        sim.run_for(1, watch)?;
    }
    Ok(())
}

/// Piles until an ask is refused at the cap. Says whether one was.
fn fill(sim: &mut Sim<M>, watch: &mut Watch) -> Result<bool, Failure> {
    for at in 0..PILES {
        let body = a_move(("Pile", "Stack", &format!("p{at}")), &format!("stack-{at}"), BIG);
        let until = now(sim) + SETTLES_WITHIN_MS;
        loop {
            match ask(sim, watch, &body)? {
                Some(Told::Applied) => break,
                Some(Told::AtItsCap) => return Ok(true),
                _ if now(sim) >= until => return Ok(false),
                _ => pass(sim, watch, 500)?,
            }
        }
    }
    Ok(false)
}

/// After a restore, the write, the read and the ask that test it, each sent again until it ends as it should.
fn follow(sim: &mut Sim<M>, watch: &mut Watch, round: usize) -> Result<(), Failure> {
    let Some(nth) = watch.back.map(|back| back.nth) else {
        return Ok(());
    };
    let until = now(sim) + SETTLES_WITHIN_MS;
    let mut at = 0_usize;
    while now(sim) < until {
        let Some(back) = watch.back.filter(|back| back.nth == nth) else {
            return Ok(());
        };
        at += 1;
        let body = if back.stage == Stage::Restored {
            a_small_write(&format!("follow-{round}-{at}"))
        } else {
            a_read()
        };
        let told = ask(sim, watch, &body)?;
        let below = watch.stood.is_some_and(|stood| stood <= back.failed_at);
        if let Some(now_back) = &mut watch.back
            && now_back.nth == nth
        {
            match back.stage {
                Stage::Wrote if told == Some(Told::Answered) && below => now_back.stage = Stage::Read,
                Stage::Read if matches!(told, Some(Told::Answered | Told::Applied)) && below => {
                    watch.tested += 1;
                    watch.back = None;
                    return Ok(());
                }
                // Past the failure's commit a kept wait would have ended too, so nothing more is tested here.
                _ if !below && watch.stood.is_some() => {
                    watch.back = None;
                    return Ok(());
                }
                _ => {}
            }
        }
        pass(sim, watch, 500)?;
    }
    Ok(())
}

/// Bursts of small writes and a pile that fails, all at once, each followed by asks until its wait has shown and ended.
fn a_round(sim: &mut Sim<M>, watch: &mut Watch, round: usize) -> Result<(), Failure> {
    for burst in 0..BURSTS {
        watch.bursts += 1;
        for at in 0..TOGETHER {
            send(sim, watch, &a_small_write(&format!("small-{round}-{burst}-{at}")))?;
        }
        send(
            sim,
            watch,
            &a_move(("Pile", "Stack", "more"), &format!("more-{round}-{burst}"), BIG),
        )?;
        for at in 0..ASKS {
            pass(sim, watch, ASK_EVERY_MS)?;
            follow(sim, watch, round)?;
            if watch.waits {
                send(sim, watch, &a_small_write(&format!("after-{round}-{burst}-{at}")))?;
            } else if watch.failed_at.is_some() {
                send(sim, watch, &a_read())?;
            } else {
                break;
            }
        }
    }
    Ok(())
}

fn judged(seed: u64) -> Result<Ending, Failure> {
    let mut watch = Watch {
        full: actor_name_of(&the_app(), &name("Sheet"), &on_the_shelf("s")),
        ..Watch::default()
    };
    let options = Options {
        nodes: vec![1],
        rates: vec![(FaultKind::DiskError, DISK_ERRORS)],
        ..Options::default()
    };
    let mut sim = Sim::<M>::start(seed, options, &mut watch)?;
    if !fill(&mut sim, &mut watch)? {
        let why = format!(
            "nothing tested: no ask was refused at the size cap; {}",
            watch.reached()
        );
        return Ok(Ending::failed(sim.trace_hash(), why));
    }
    let until = now(&sim) + ROUNDS_MS;
    let mut round = 0_usize;
    while now(&sim) < until && watch.tested < ENOUGH {
        round += 1;
        a_round(&mut sim, &mut watch, round)?;
    }
    if watch.tested == 0 {
        let why = format!(
            "nothing tested: no restore to before a size cap failure was followed through in {round} rounds; {}",
            watch.reached()
        );
        return Ok(Ending::failed(sim.trace_hash(), why));
    }
    Ok(Ending::passed(sim.trace_hash()))
}

pub fn a_restore_to_before_a_size_cap_failure_ends_its_waits(seed: u64) -> Ending {
    judged(seed).unwrap_or_else(|failure| {
        let why = format!("transition {}: {}", failure.transition, failure.message);
        Ending::failed(failure.trace, why)
    })
}
