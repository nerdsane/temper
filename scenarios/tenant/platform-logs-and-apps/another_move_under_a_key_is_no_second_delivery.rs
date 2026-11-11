//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! One key on a platform log is one write, under the commit rules of any other actor. The same write again, by the
//! same caller, as the same move with the same input, is told its first receipt and does nothing, whatever else was
//! tried under that key since and whoever holds the log now. Anything else under that key, another move, another caller
//! or other input, is a typed conflict that writes nothing and hears nothing of what the first said: not its position,
//! not what it made. So a rename under a create's key does not read as the create having happened, a create delivered
//! again after one makes no second app, and a rotation to other keys is never reported done while the old ones stay.
//!
//! Under the seed's faults, a few keys are fought over by writes that differ in each of those ways. One write at most
//! gets a receipt under a key, always the same one, and a write told it conflicts never gets one later.
use super::script::{
    Caller, NODES, Watch, bind_input, claim_input, get, input, key_version, pair_input, person, rotate_input, text,
    the_platform,
};
use crate::Ending;
use crate::client::{self, Ask, Asks, To, Way};
use crate::workload::folded;
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, IssuerAudience, Name, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply,
    PlatformRequest, Value, app_in, app_value, field, tenant_in,
};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};

/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;
const STEPS_UNDER_FAULTS: usize = 3_000;
const ASKS_UNDER_FAULTS: u64 = 60;
/// The keys fought over, far above any the script uses.
const FOUGHT_OVER: [u64; 6] = [1_000_001, 1_000_002, 1_000_003, 1_000_004, 1_000_005, 1_000_006];
/// A run goes on to more seeds until the faults have let it see a repeat and a conflict.
const MOST_SEEDS: u64 = 16;

/// What makes a write that write, beside its key: its input as resolved, so the same input in another order is the same.
fn write_of(request: &PlatformRequest) -> String {
    let mut asked = request.input.clone();
    asked.sort_by(|one, two| one.0.cmp(&two.0));
    format!("{} {asked:?} {:?}", request.action.word(), request.principal)
}

#[derive(Debug, Default)]
struct OneWritePerKey {
    watch: Watch,
    asks_left: u64,
    /// What the seed's workload draws from, each with the log it asks and no key of its own.
    writes: Vec<(String, PlatformRequest)>,
    /// The write each key on each log gave a receipt to, and that receipt.
    receipts: BTreeMap<(String, u64), (String, PlatformReply)>,
    told_conflict: BTreeSet<(String, u64, String)>,
    repeats: u64,
    conflicts: u64,
}

impl OneWritePerKey {
    fn answered(&mut self, log: &str, asked: &PlatformRequest, reply: &PlatformReply) -> Result<(), String> {
        let write = write_of(asked);
        let at = (log.to_owned(), asked.key);
        let told = (log.to_owned(), asked.key, write.clone());
        match reply {
            PlatformReply::Applied { .. } => {
                if self.told_conflict.contains(&told) {
                    return Err(format!("{at:?}: {write} was told it conflicts, and then got a receipt"));
                }
                match self.receipts.get(&at) {
                    None => {
                        self.receipts.insert(at, (write, reply.clone()));
                    }
                    Some((winner, _)) if *winner != write => {
                        return Err(format!("{at:?}: {write} got a receipt, and so did {winner}"));
                    }
                    Some((_, receipt)) if receipt != reply => {
                        return Err(format!("{at:?}: {write} was told {reply:?}, and first {receipt:?}"));
                    }
                    Some(_) => self.repeats += 1,
                }
            }
            PlatformReply::Refused {
                reason: PlatformRefusal::KeyConflict,
                ..
            } => {
                if self.receipts.get(&at).is_some_and(|(winner, _)| *winner == write) {
                    return Err(format!("{at:?}: a repeat of {write} was told it conflicts"));
                }
                self.told_conflict.insert(told);
                self.conflicts += 1;
            }
            PlatformReply::Refused { .. } | PlatformReply::Found { .. } => {}
        }
        Ok(())
    }
}

impl Scenario for OneWritePerKey {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.writes.is_empty() {
            return None;
        }
        self.asks_left = self.asks_left.checked_sub(1)?;
        let (log, write) = self.writes.get(rng.choose(self.writes.len()))?;
        let request = PlatformRequest {
            key: FOUGHT_OVER[rng.choose(FOUGHT_OVER.len())],
            ..write.clone()
        };
        Some(Request {
            actor: log.clone(),
            body: request.to_bytes().ok()?,
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { actor, body, reply, .. } = event {
            let misread = |what: &str, why| format!("a platform {what} did not read: {why:?}");
            let asked = PlatformRequest::from_bytes(body).map_err(|why| misread("request", why))?;
            let answer = PlatformReply::from_bytes(reply).map_err(|why| misread("reply", why))?;
            self.answered(actor, &asked, &answer)?;
        }
        self.watch.heard(event)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.watch.in_node(node)
    }
}

struct Run {
    sim: Sim<PlatformMachine>,
    heard: OneWritePerKey,
    seed: u64,
    next_key: u64,
    turns: Schedule,
}

impl Run {
    fn fail<T>(&self, message: impl Into<String>) -> Result<T, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    /// One delivery, first from the node the seed picks, as the scenarios' one client asks (decision 164 (h)): the seed's
    /// schedule and its faults go on while it waits, and a write told it may have run, or told nothing, is asked again
    /// only with the same body, so under the same key, which settles what is still unknown (S-COMMIT-03).
    fn deliver(&mut self, log: &str, request: &PlatformRequest) -> Result<PlatformReply, Failure> {
        let Ok(body) = request.to_bytes() else {
            return self.fail("a request has no form");
        };
        let from = NODES[self.turns.choose(NODES.len())];
        let ask = Ask {
            way: Way::Shell,
            is: Asks::of(&body),
            actor: log,
            body: &body,
        };
        let Some(Event::Answered { reply, .. }) =
            client::ask_to(&mut self.sim, &mut self.heard, To::Prefer(from), ask)?.ended
        else {
            return self.fail(format!("{} on {log} was never answered", request.action.word()));
        };
        match PlatformReply::from_bytes(&reply) {
            Ok(reply) => Ok(reply),
            Err(why) => self.fail(format!("an answer does not read: {why:?}")),
        }
    }

    fn request(&mut self, who: &Caller, action: PlatformAction, keys: Vec<(String, Value)>) -> PlatformRequest {
        self.next_key += 1;
        PlatformRequest {
            key: self.next_key,
            action,
            input: keys,
            principal: who.principal.clone(),
            verified_under: who.verified_under.clone(),
        }
    }

    fn committed(&mut self, log: &str, request: &PlatformRequest) -> Result<PlatformReply, Failure> {
        let told = self.deliver(log, request)?;
        if matches!(told, PlatformReply::Applied { .. }) {
            return Ok(told);
        }
        self.fail(format!(
            "{} on {log} should have committed: {told:?}",
            request.action.word()
        ))
    }

    fn rows_on(&self, log: &str) -> usize {
        let world = self.sim.world();
        let longest = world
            .nodes()
            .iter()
            .filter_map(|node| node.rows(log, LOG_PREFIX).ok().flatten())
            .map(|rows| rows.len())
            .max();
        longest.unwrap_or(0)
    }

    /// This write, under a key that holds another: a typed conflict, and nothing written.
    fn conflicts(&mut self, log: &str, what: &str, request: &PlatformRequest) -> Result<(), Failure> {
        let before = self.rows_on(log);
        let told = self.deliver(log, request)?;
        if !matches!(
            told,
            PlatformReply::Refused {
                reason: PlatformRefusal::KeyConflict,
                ..
            }
        ) {
            return self.fail(format!("{what} under one key should conflict, and answered {told:?}"));
        }
        let after = self.rows_on(log);
        if after != before {
            return self.fail(format!(
                "{what} under one key took its log from {before} to {after} rows"
            ));
        }
        Ok(())
    }

    /// This write again: its first receipt whole, and nothing written.
    fn repeats(
        &mut self,
        log: &str,
        what: &str,
        request: &PlatformRequest,
        first: &PlatformReply,
    ) -> Result<(), Failure> {
        let before = self.rows_on(log);
        let told = self.deliver(log, request)?;
        if told != *first {
            return self.fail(format!(
                "{what} was told {told:?}, and its first receipt said {first:?}"
            ));
        }
        let after = self.rows_on(log);
        if after != before {
            return self.fail(format!("{what} took its log from {before} to {after} rows"));
        }
        Ok(())
    }

    /// Whichever node holds this log dies, and the others take it over. A log with no pending work is taken over only
    /// once it is asked, so a read of this pair's binding has its new holder load it, and its rows can be counted.
    fn holder_dies(&mut self, log: &str, pair: &IssuerAudience) -> Result<(), Failure> {
        let world = self.sim.world();
        let holder = world.nodes().iter().find(|node| node.ready(log)).map(NodeView::id);
        if let Some(holder) = holder {
            self.sim.apply(Step::Crash(holder), &mut self.heard)?;
            let others: Vec<u64> = NODES.into_iter().filter(|node| *node != holder).collect();
            self.sim.pass(LEASE_PASSED_MS, &others, &mut self.heard)?;
            self.sim.apply(Step::Boot(holder), &mut self.heard)?;
            self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        }
        self.read_keys(log, pair)?;
        Ok(())
    }

    /// The name this app reads under.
    fn read_name(&mut self, log: &str, app: AppId) -> Result<Option<Value>, Failure> {
        let read = self.request(
            &the_platform(),
            PlatformAction::ReadApp,
            input([(field::APP, app_value(app))]),
        );
        match self.deliver(log, &read)? {
            PlatformReply::Found { fact, .. } => Ok(get(&fact, field::READABLE_NAME).ok().cloned()),
            other => self.fail(format!("an app that is there read {other:?}")),
        }
    }

    /// The version of the key set this pair reads under.
    fn read_keys(&mut self, log: &str, pair: &IssuerAudience) -> Result<Option<u64>, Failure> {
        let read = self.request(&the_platform(), PlatformAction::ReadBinding, pair_input(pair));
        match self.deliver(log, &read)? {
            PlatformReply::Found { fact, .. } => Ok(get(&fact, field::KEYS).ok().and_then(key_version)),
            other => self.fail(format!("a binding that is there read {other:?}")),
        }
    }
}

fn of(word: &str) -> Name {
    Name::parse(word).expect("a word here is a name")
}

/// A tenant, with a binding that signs people in, and the actor of its log.
fn tenant(run: &mut Run, pair: &IssuerAudience) -> Result<String, Failure> {
    let platform = the_platform();
    let create = run.request(&platform, PlatformAction::CreateTenant, vec![]);
    let PlatformReply::Applied { made, .. } = run.committed(CLUSTER_LOG, &create)? else {
        return run.fail("a tenant's create did not commit");
    };
    let id = made.get(&of(field::TENANT)).and_then(tenant_in);
    let (Some(id), Some(Value::Text(log))) = (id, made.get(&of(field::LOG)).cloned()) else {
        return run.fail(format!("a tenant's create made {made:?}"));
    };
    let claim = run.request(&platform, PlatformAction::ClaimPair, claim_input(pair, id));
    let PlatformReply::Applied {
        position: claimed_at, ..
    } = run.committed(CLUSTER_LOG, &claim)?
    else {
        return run.fail("a claim did not commit");
    };
    let bind = run.request(
        &platform,
        PlatformAction::BindIssuer,
        bind_input(pair, 1, true, false, claimed_at),
    );
    run.committed(&log, &bind)?;
    Ok(log.to_string())
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let pair = IssuerAudience {
        issuer: "https://acme.example/people".to_owned(),
        audience: "records".to_owned(),
    };
    let log = tenant(run, &pair)?;
    let ann = person("ann", &pair);
    let bob = person("bob", &pair);
    let create_app = run.request(
        &ann,
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("first"))]),
    );
    let made_app = run.committed(&log, &create_app)?;
    let PlatformReply::Applied { made, .. } = &made_app else {
        return run.fail("an app's create did not commit");
    };
    let Some(app) = made.get(&of(field::APP)).and_then(app_in) else {
        return run.fail(format!("an app's create made {made:?}"));
    };

    // Another move by the same caller, then the first again: its receipt, and no second app.
    let rename = PlatformRequest {
        action: PlatformAction::RenameApp,
        input: input([(field::APP, app_value(app)), (field::READABLE_NAME, text("second"))]),
        ..create_app.clone()
    };
    run.conflicts(&log, "a rename by the same caller", &rename)?;
    run.repeats(&log, "a create delivered again after a rename", &create_app, &made_app)?;
    if run.read_name(&log, app)? != Some(text("first")) {
        return run.fail("a rename told it conflicts changed its app's name");
    }
    // A move with nothing to find conflicts before it looks.
    let delete_nothing = PlatformRequest {
        action: PlatformAction::DeleteApp,
        input: input([(field::APP, app_value(AppId::new(7)))]),
        ..create_app.clone()
    };
    run.conflicts(&log, "a delete of no app", &delete_nothing)?;
    // Keys are not per caller: the same number and the same move from another caller is no delivery of this one.
    let bobs = PlatformRequest {
        principal: bob.principal.clone(),
        verified_under: bob.verified_under.clone(),
        ..create_app.clone()
    };
    run.conflicts(&log, "the same create by another caller", &bobs)?;
    // The same caller and move with other input is another write.
    let other_name = PlatformRequest {
        input: input([(field::READABLE_NAME, text("other"))]),
        ..create_app.clone()
    };
    run.conflicts(&log, "the same create with another name", &other_name)?;
    run.repeats(
        &log,
        "a create delivered again after every conflict",
        &create_app,
        &made_app,
    )?;

    // A rotation to other keys under a rotation's key is not reported done, and the keys stay as the first made them.
    let platform = the_platform();
    let to_k2 = run.request(&platform, PlatformAction::RotateKeys, rotate_input(&pair, 2));
    let rotated = run.committed(&log, &to_k2)?;
    let to_k3 = PlatformRequest {
        input: rotate_input(&pair, 3),
        ..to_k2.clone()
    };
    run.conflicts(&log, "a rotation to other keys", &to_k3)?;
    if run.read_keys(&log, &pair)? != Some(2) {
        return run.fail("a rotation told it conflicts changed the binding's keys");
    }
    // The same input in another order is the same write.
    let mut reordered = to_k2.clone();
    reordered.input.reverse();
    run.repeats(&log, "a rotation with its input in another order", &reordered, &rotated)?;

    // A new holder reads all of it from the log.
    run.holder_dies(&log, &pair)?;
    run.repeats(
        &log,
        "a create delivered again under a new holder",
        &create_app,
        &made_app,
    )?;
    run.conflicts(&log, "a rename under a new holder", &rename)?;
    run.conflicts(&log, "a rotation to other keys under a new holder", &to_k3)?;
    run.repeats(&log, "a rotation delivered again under a new holder", &to_k2, &rotated)?;
    if run.read_keys(&log, &pair)? != Some(2) || run.read_name(&log, app)? != Some(text("first")) {
        return run.fail("a new holder reads what a conflict was told it did not change");
    }

    // What the seed's faults fight over.
    let as_write = |who: &Caller, action, asked| PlatformRequest {
        key: 0,
        action,
        input: asked,
        principal: who.principal.clone(),
        verified_under: who.verified_under.clone(),
    };
    let rename_to = |word: &str| input([(field::APP, app_value(app)), (field::READABLE_NAME, text(word))]);
    let named = |word: &str| input([(field::READABLE_NAME, text(word))]);
    let writes = vec![
        as_write(&platform, PlatformAction::RotateKeys, rotate_input(&pair, 2)),
        as_write(&platform, PlatformAction::RotateKeys, rotate_input(&pair, 3)),
        as_write(&ann, PlatformAction::RenameApp, rename_to("fought_one")),
        as_write(&ann, PlatformAction::RenameApp, rename_to("fought_two")),
        as_write(&bob, PlatformAction::RenameApp, rename_to("not_his")),
        as_write(&ann, PlatformAction::CreateApp, named("fought_three")),
        as_write(&bob, PlatformAction::CreateApp, named("fought_three")),
    ];
    run.heard.writes = writes.into_iter().map(|write| (log.clone(), write)).collect();
    run.heard.asks_left = ASKS_UNDER_FAULTS;
    run.heard.repeats = 0;
    run.heard.conflicts = 0;
    Ok(())
}

/// One seed, its script and then its faults: what its faults let it see, and its trace.
fn one_seed(seed: u64) -> Result<(u64, u64, String), Ending> {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    let mut heard = OneWritePerKey::default();
    let sim = match Sim::<PlatformMachine>::start(seed, options, &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Err(Ending::failed(failure.trace, failure.message)),
    };
    let mut run = Run {
        sim,
        heard,
        seed,
        next_key: 0,
        turns: Schedule::stream(seed, "another-move-under-a-key"),
    };
    let went = script(&mut run).and_then(|()| run.sim.run(&mut run.heard));
    match went {
        Ok(()) => Ok((run.heard.repeats, run.heard.conflicts, run.sim.trace_hash())),
        Err(failure) => Err(Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        )),
    }
}

pub fn run(seed: u64) -> Ending {
    let (mut repeats, mut conflicts) = (0, 0);
    let mut hashes = vec![];
    for one in seed..seed.saturating_add(MOST_SEEDS) {
        match one_seed(one) {
            Ok((saw_repeats, saw_conflicts, hash)) => {
                repeats += saw_repeats;
                conflicts += saw_conflicts;
                hashes.push(hash);
            }
            Err(mut failed) => {
                hashes.push(failed.trace);
                failed.trace = folded(&hashes);
                return failed;
            }
        }
        if repeats > 0 && conflicts > 0 {
            return Ending::passed(folded(&hashes));
        }
    }
    Ending::failed(
        folded(&hashes),
        format!("over {MOST_SEEDS} seeds under faults, {repeats} repeats and {conflicts} conflicts were answered"),
    )
}
