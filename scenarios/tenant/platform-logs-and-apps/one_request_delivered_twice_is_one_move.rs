//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! A platform log is an actor like any other, and one request delivered twice is one move. Its second delivery
//! answers what the first answered, whatever has happened on the log since, under a new holder too: the same
//! position, the same positions read, the same ids made. The log has one row of it, so a tenant or an app it made is
//! one tenant or one app. The same key from another caller, or asking another move, is no second delivery: it hears
//! nothing of what the first caller's move said.
//!
//! On every view of every platform log, under the seed's faults and its duplicated frames, no key is in two rows
//! of one move, and a request is in as many rows as it is moves.
use super::script::{
    NODES, TenantMade, Watch, bind_input, claim_input, get, input, pair_input, person, rotate_input, text,
    the_platform, user,
};
use crate::Ending;
use crate::client::{self, Ask, Asks, To, Way};
use std::collections::BTreeMap;
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{
    CLUSTER_LOG, IssuerAudience, Name, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, Value, app_in,
    app_value, field, tenant_in,
};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};

/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;
const STEPS_UNDER_FAULTS: usize = 3_000;
const ASKS_UNDER_FAULTS: u64 = 60;
const FIRST_KEY_UNDER_FAULTS: u64 = 1_000_000;

/// What a run hears and what it holds on every view of every log.
#[derive(Debug, Default)]
struct OneRowEach {
    watch: Watch,
    unread: std::collections::BTreeSet<(u64, String)>,
    asks_left: u64,
    /// The key of a workload's last ask, far above any a script uses.
    next_key: u64,
}

impl OneRowEach {
    fn hold(log: &str, commits: &[CommitRecord]) -> Result<(), String> {
        let mut seen: BTreeMap<(&CommitKey, &Name, String), u64> = BTreeMap::new();
        for commit in commits {
            let move_of_it = (&commit.key, &commit.action, format!("{:?}", commit.principal));
            if let Some(first) = seen.insert(move_of_it, commit.position) {
                return Err(format!(
                    "{log} holds one request's key at {first} and {}, each as {}",
                    commit.position,
                    commit.action.as_str()
                ));
            }
        }
        Ok(())
    }
}

impl Scenario for OneRowEach {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        self.asks_left = self.asks_left.checked_sub(1)?;
        self.next_key += 1;
        let request = PlatformRequest {
            key: self.next_key,
            action: PlatformAction::CreateTenant,
            input: vec![],
            principal: the_platform().principal,
            verified_under: None,
        };
        Some(Request {
            actor: CLUSTER_LOG.to_owned(),
            body: request.to_bytes().ok()?,
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            _ => {}
        }
        self.watch.heard(event)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            if let Some(rows) = node.rows(&actor, LOG_PREFIX)? {
                self.unread.remove(&(node.id(), actor.clone()));
                let mut commits = Vec::with_capacity(rows.len());
                for (_, row) in &rows {
                    commits.push(CommitRecord::from_row(row).map_err(|why| format!("{actor}: {why:?}"))?);
                }
                Self::hold(&actor, &commits)?;
            }
        }
        Ok(())
    }
}

struct Run {
    sim: Sim<PlatformMachine>,
    heard: OneRowEach,
    seed: u64,
    next_key: u64,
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

    /// One delivery, first from this node if it takes work, as the scenarios' one client asks (decision 164 (h)): the
    /// seed's schedule and its faults go on while it waits, and a write told it may have run, or told nothing, is asked
    /// again only with the same body, so under the same key, which settles what is still unknown (S-COMMIT-03).
    fn deliver(&mut self, from: u64, log: &str, request: &PlatformRequest) -> Result<PlatformReply, Failure> {
        let body = match request.to_bytes() {
            Ok(body) => body,
            Err(why) => return self.fail(format!("a request has no form: {why:?}")),
        };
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

    fn request(
        &mut self,
        who: &super::script::Caller,
        action: PlatformAction,
        keys: Vec<(String, Value)>,
    ) -> PlatformRequest {
        self.next_key += 1;
        PlatformRequest {
            key: self.next_key,
            action,
            input: keys,
            principal: who.principal.clone(),
            verified_under: who.verified_under.clone(),
        }
    }

    /// One move, delivered three times: once, again from another node, and again after its holder has been replaced
    /// with other moves in between. Each answers the same, and the log has one row of it.
    fn delivered_often(&mut self, log: &str, request: &PlatformRequest) -> Result<PlatformReply, Failure> {
        let before = self.rows_on(log);
        let first = self.deliver(1, log, request)?;
        if !matches!(first, PlatformReply::Applied { .. }) {
            return self.fail(format!(
                "{} on {log} should have committed: {first:?}",
                request.action.word()
            ));
        }
        // Again from another node: one that takes work now, so the one client's first try goes by it. With none, the
        // client sends by whichever does, as it would for any caller.
        let world = self.sim.world();
        let other = world
            .nodes()
            .iter()
            .filter(|node| node.id() != 1 && node.admitting() && !node.stalled())
            .map(NodeView::id)
            .min()
            .unwrap_or(2);
        let again = self.deliver(other, log, request)?;
        if again != first {
            return self.fail(format!(
                "{} on {log} was delivered twice: its first delivery answered {first:?}, its second {again:?}",
                request.action.word()
            ));
        }
        let after = self.rows_on(log);
        if after != before + 1 {
            return self.fail(format!(
                "{} on {log} was delivered twice, and took its log from {before} to {after} rows",
                request.action.word()
            ));
        }
        Ok(first)
    }

    /// Whichever node holds this log dies, and the others take it over.
    fn holder_dies(&mut self, log: &str) -> Result<(), Failure> {
        let world = self.sim.world();
        let holder = world.nodes().iter().find(|node| node.ready(log)).map(NodeView::id);
        let Some(holder) = holder else { return Ok(()) };
        self.sim.apply(Step::Crash(holder), &mut self.heard)?;
        let others: Vec<u64> = NODES.into_iter().filter(|node| *node != holder).collect();
        self.sim.pass(LEASE_PASSED_MS, &others, &mut self.heard)?;
        self.sim.apply(Step::Boot(holder), &mut self.heard)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok(())
    }
}

fn tenant_of(run: &mut Run) -> Result<TenantMade, Failure> {
    let platform = the_platform();
    let create = run.request(&platform, PlatformAction::CreateTenant, vec![]);
    let made = run.delivered_often(CLUSTER_LOG, &create)?;
    let PlatformReply::Applied { position, made, .. } = made else {
        return run.fail("a tenant's create did not commit");
    };
    let tenant = match get(&made, field::TENANT).ok().and_then(tenant_in) {
        Some(tenant) => tenant,
        None => return run.fail(format!("a tenant's create made {made:?}")),
    };
    let Some(Value::Text(log)) = made.get(&Name::parse(field::LOG).expect("a name")) else {
        return run.fail(format!("a tenant's create made {made:?}"));
    };
    let pair = |issuer: &str, audience: &str| IssuerAudience {
        issuer: format!("https://acme.example/{issuer}"),
        audience: audience.to_owned(),
    };
    Ok(TenantMade {
        id: tenant,
        log: log.to_string(),
        made_at: position,
        people: pair("people", "records"),
        managing: pair("control", "apps"),
        plain: pair("uploads", "records"),
    })
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let platform = the_platform();
    let tenant = tenant_of(run)?;
    let log = tenant.log.clone();
    // A move that read another log: the second delivery names the same positions.
    let claim = run.request(
        &platform,
        PlatformAction::ClaimPair,
        claim_input(&tenant.people, tenant.id),
    );
    let PlatformReply::Applied { position: claim_at, .. } = run.delivered_often(CLUSTER_LOG, &claim)? else {
        return run.fail("a claim did not commit");
    };
    let bind_people = run.request(
        &platform,
        PlatformAction::BindIssuer,
        bind_input(&tenant.people, 1, true, false, claim_at),
    );
    let bound = run.delivered_often(&log, &bind_people)?;
    let PlatformReply::Applied { read, .. } = &bound else {
        return run.fail("a binding did not commit");
    };
    if !read
        .iter()
        .any(|one| one.log == CLUSTER_LOG && one.position == claim_at)
    {
        return run.fail(format!("a binding's answer read {read:?}, not the claim at {claim_at}"));
    }
    let claim = run.request(
        &platform,
        PlatformAction::ClaimPair,
        claim_input(&tenant.managing, tenant.id),
    );
    let PlatformReply::Applied { position: claim_at, .. } = run.delivered_often(CLUSTER_LOG, &claim)? else {
        return run.fail("a claim did not commit");
    };
    let bind_managing = run.request(
        &platform,
        PlatformAction::BindIssuer,
        bind_input(&tenant.managing, 1, false, true, claim_at),
    );
    run.delivered_often(&log, &bind_managing)?;
    // Each kind of move that changes something, whoever may ask it.
    let ann = person("ann", &tenant.people);
    let create_app = run.request(
        &ann,
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("first"))]),
    );
    let made_app = run.delivered_often(&log, &create_app)?;
    let PlatformReply::Applied {
        position: app_at, made, ..
    } = &made_app
    else {
        return run.fail("an app's create did not commit");
    };
    let Some(app) = made.get(&Name::parse(field::APP).expect("a name")).and_then(app_in) else {
        return run.fail(format!("an app's create made {made:?}"));
    };
    let app_at = *app_at;
    let rotate = run.request(&platform, PlatformAction::RotateKeys, rotate_input(&tenant.people, 2));
    let rotated = run.delivered_often(&log, &rotate)?;
    let record = run.request(
        &platform,
        PlatformAction::RecordIdentity,
        input([(field::USER, user("ann")), (field::ISSUER, text(&tenant.people.issuer))]),
    );
    run.delivered_often(&log, &record)?;
    let rename = run.request(
        &ann,
        PlatformAction::RenameApp,
        input([(field::APP, app_value(app)), (field::READABLE_NAME, text("second"))]),
    );
    run.delivered_often(&log, &rename)?;

    // Long after, and under a new holder, a request's answer is its first delivery's.
    run.holder_dies(&log)?;
    let later = run.deliver(2, &log, &create_app)?;
    if later != made_app {
        return run.fail(format!(
            "an app's create was delivered again under a new holder and answered {later:?}, not {made_app:?}"
        ));
    }
    let later = run.deliver(3, &log, &rotate)?;
    if later != rotated {
        return run.fail(format!(
            "a rotation delivered again answered {later:?}, not {rotated:?}"
        ));
    }
    let read = run.request(&platform, PlatformAction::ReadBinding, pair_input(&tenant.people));
    let PlatformReply::Found { fact, .. } = run.deliver(1, &log, &read)? else {
        return run.fail("a binding that is there did not read");
    };
    if get(&fact, field::KEYS).ok().and_then(super::script::key_version) != Some(2) {
        return run.fail(format!("a rotation delivered again undid what came after it: {fact:?}"));
    }

    // Another caller's move under that key is no second delivery of it: it hears nothing of what the first said.
    let bob = person("bob", &tenant.people);
    let under_its_key = PlatformRequest {
        principal: bob.principal.clone(),
        verified_under: bob.verified_under.clone(),
        input: input([(field::READABLE_NAME, text("bobs"))]),
        ..create_app.clone()
    };
    let told = run.deliver(1, &log, &under_its_key)?;
    if matches!(&told, PlatformReply::Applied { position, .. } if *position == app_at) || told == made_app {
        return run.fail(format!(
            "another caller under one key was told the first caller's receipt: {told:?}"
        ));
    }
    // And so is another move by the same caller.
    let other_move = PlatformRequest {
        action: PlatformAction::RenameApp,
        principal: ann.principal.clone(),
        verified_under: ann.verified_under.clone(),
        input: input([(field::APP, app_value(app)), (field::READABLE_NAME, text("third"))]),
        ..create_app.clone()
    };
    let told = run.deliver(1, &log, &other_move)?;
    if matches!(&told, PlatformReply::Applied { position, .. } if *position == app_at) || told == made_app {
        return run.fail(format!(
            "another move under one key was told the first move's receipt: {told:?}"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    let mut heard = OneRowEach {
        next_key: FIRST_KEY_UNDER_FAULTS,
        ..OneRowEach::default()
    };
    let sim = match Sim::<PlatformMachine>::start(seed, options, &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Run {
        sim,
        heard,
        seed,
        next_key: 0,
    };
    let went = script(&mut run).and_then(|()| {
        run.heard.asks_left = ASKS_UNDER_FAULTS;
        run.sim.run(&mut run.heard)
    });
    match went {
        Ok(()) => Ending::passed(run.sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
