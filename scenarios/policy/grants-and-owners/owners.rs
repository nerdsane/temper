//! What the scenarios of an app's owners share. A run has two simulators, one after the other, as a run of who is
//! calling does: one holds a tenant's platform log, where real credentials through the real door make an app or erase
//! a person, and one holds that app's control actor, which hears what that log's commits tell it through the real
//! [`owner_news`].
//!
//! Every transition of the second holds what S-POLICY-09 says of the log itself, however the run got there: the owners
//! change only by a current owner's move that leaves one, or by the platform, which adds one only to an app that has
//! none and otherwise only says who was erased, and only a current owner accepts a diff.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::policy::{Grantable, Policy};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::OpaqueId;
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::caller::{CallerDoor, VerifiedCaller};
use temper_kernel::commit::{CommitRecord, Serving};
use temper_kernel::control::{
    AdmissionOutcome, CONTROL_ACTOR, ControlRefusal, ControlReply, ControlRequest, GrantAsked, accepted_diffs,
    owner_news, owners_in,
};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{AppId, PlatformMachine};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World as SimWorld};

use crate::Ending;
use crate::auth_caller_identity::{
    Claims, Issuer, Marks, Stop, Tenant, World, door_of, in_a_world, name, presenting, with_faults,
};
use crate::workload::folded;

/// What the app serves, and a bundle a proposal can name.
const FIRST: &str = "bundle-first";
const SECOND: &str = "bundle-second";
/// A role and a group an app happens to call what the kernel calls its owners.
pub const OWNER_ROLE: &str = "owner";
pub const OWNERS_GROUP: &str = "owners";
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 4;
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;
/// One ask in this many finds the actor's holder has just died.
const REPLACED_ONE_IN: usize = 8;
const TRANSITIONS: usize = 3_000;

pub fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

pub fn an_app() -> Principal {
    Principal::verified(CallerKind::App, OpaqueId::new("some-app".to_owned()), None)
}

pub fn anonymous() -> Principal {
    Principal::verified(CallerKind::Anonymous, OpaqueId::new("anonymous".to_owned()), None)
}

/// The callers of a run, each as the real door verified a real credential.
pub struct People {
    pub ann: VerifiedCaller,
    pub bob: VerifiedCaller,
    pub cara: VerifiedCaller,
    pub dan: VerifiedCaller,
    /// Holds no owner grant, and in the scenarios that say so a role or a group called owner.
    pub mallory: VerifiedCaller,
    pub for_ann: VerifiedCaller,
    pub for_bob: VerifiedCaller,
}

/// An app a tenant's log made, and what that log has told its control actor.
#[derive(Clone, Debug)]
pub struct OneApp {
    pub id: AppId,
    pub control: String,
    pub news: Vec<ControlRequest>,
}

/// What the first simulator leaves for the second.
pub struct Installed {
    pub tenant: Tenant,
    pub site: Issuer,
    pub people: People,
    pub app: OneApp,
    pub more: Vec<OneApp>,
    /// Who ann's credential says she is once she is erased and comes back, if she was.
    pub ann_again: Option<Principal>,
}

/// The name the runtime holds an app's control actor under.
fn control_of(tenant: &Tenant, app: AppId) -> Result<String, Stop> {
    let prefix = tenant
        .log
        .strip_suffix("platform")
        .ok_or("a tenant's log has its name")?;
    Ok(format!("{prefix}a{:032x}-{CONTROL_ACTOR}", app.bits()))
}

/// What this tenant's log, as it stands, has told this app's control actor.
pub fn news_of(world: &mut World<PlatformMachine>, tenant: &Tenant, app: AppId) -> Result<Vec<ControlRequest>, Stop> {
    let commits = world.log_of(&tenant.log)?;
    Ok(commits.iter().filter_map(|commit| owner_news(commit, app)).collect())
}

/// This app as the tenant's log stands now.
pub fn one_app(world: &mut World<PlatformMachine>, tenant: &Tenant, id: AppId) -> Result<OneApp, Stop> {
    Ok(OneApp {
        id,
        control: control_of(tenant, id)?,
        news: news_of(world, tenant, id)?,
    })
}

/// A tenant with a site that signs its people in and manages apps, everyone's credential through the real door, and
/// an app ann made.
pub fn install(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Installed, Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    world.bind(&tenant, &site, "apps", Marks::APPS)?;
    let now = world.now_ms();
    let mut verified = |claims: &Claims, who: &str| world.verified(door, &presenting(&site.signed(claims)), who);
    let of = |subject: &str| Claims::of("records", subject, now);
    let for_of = |subject: &str| Claims::of("apps", subject, now).by_program("control");
    let people = People {
        ann: verified(&of("subject-ann-oo01"), "ann")?,
        bob: verified(&of("subject-bob-oo02"), "bob")?,
        cara: verified(&of("subject-cara-oo03"), "cara")?,
        dan: verified(&of("subject-dan-oo04"), "dan")?,
        mallory: verified(&of("subject-mallory-oo05"), "mallory")?,
        for_ann: verified(&for_of("subject-ann-oo01"), "an agent for ann")?,
        for_bob: verified(&for_of("subject-bob-oo02"), "an agent for bob")?,
    };
    for (agent, person) in [(&people.for_ann, &people.ann), (&people.for_bob, &people.bob)] {
        if agent.principal.acting_for() != Some(person.principal.id()) {
            return Err(format!(
                "{:?} acts for no one here, and must act for {:?}",
                agent.principal, person.principal
            )
            .into());
        }
    }
    let id = world.app_by(&tenant, &people.ann, "hers")?;
    let app = one_app(world, &tenant, id)?;
    Ok(Installed {
        tenant,
        site,
        people,
        app,
        more: vec![],
        ann_again: None,
    })
}

/// A bundle that declares a role and a group called what the kernel calls its owners, and whose own moves are not at
/// issue here.
fn bundle() -> HeldBundle {
    let app = App {
        records: vec![],
        policy: Policy {
            groups: vec![name(OWNERS_GROUP)],
            roles: vec![name(OWNER_ROLE)],
            statements: vec![],
        },
        actions: vec![],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    };
    let serving = Serving {
        bundle: FIRST.to_owned(),
        control_position: 0,
    };
    HeldBundle::of(app, serving).also_compiled(SECOND)
}

/// What admission's tools wrote of this bundle, as the store holds it: a verdict admitting it.
fn verdict_admitting(bundle: &str) -> String {
    let versions = THIS_RELEASE;
    format!(
        "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
        versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
    )
}

/// A log is held to S-POLICY-09 at each of its positions, from what that position's prefix says.
pub fn hold(actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
    let mut before = BTreeSet::new();
    for (at, commit) in commits.iter().enumerate() {
        let through = &commits[..=at];
        let after: BTreeSet<OpaqueId> = owners_in(through).into_iter().collect();
        let here = format!("{actor}, {} at position {}", commit.action.as_str(), commit.position);
        let who = &commit.principal;
        let is_owner = who.kind() == CallerKind::Person && before.contains(who.id());
        if after != before {
            let gained = after.difference(&before).count();
            let lost = before.difference(&after).count();
            let allowed = if who.kind() == CallerKind::Platform {
                gained == 0 || (gained == 1 && lost == 0 && before.is_empty())
            } else {
                is_owner && !after.is_empty()
            };
            if !allowed {
                return Err(format!(
                    "{here}: {who:?} took the owners from {before:?} to {after:?}, which only a current owner's move that leaves one may do, or the platform for an app that has none"
                ));
            }
        }
        let accepted = accepted_diffs(through);
        if accepted.iter().any(|one| one.position == commit.position) && !is_owner {
            return Err(format!(
                "{here}: {who:?} accepted a diff, and the owners were {before:?}"
            ));
        }
        before = after;
    }
    Ok(())
}

/// The seed's moves under its faults: anyone asks anything, under a key of its own.
#[derive(Debug)]
pub struct Work {
    pub actor: String,
    pub callers: Vec<Principal>,
    pub holders: Vec<OpaqueId>,
    pub diff: Diff,
    pub next: u64,
}

impl Work {
    fn draw(&mut self, rng: &mut Schedule) -> Option<Request> {
        let principal = self.callers[rng.choose(self.callers.len())].clone();
        let holder = self.holders[rng.choose(self.holders.len())].clone();
        self.next += 1;
        let key = format!("work-{}", self.next);
        let grant = GrantAsked::of(holder.clone(), Grantable::Ownership);
        let asked = match rng.choose(5) {
            0 => ControlRequest::Give { grant, principal, key },
            1 => ControlRequest::Take { grant, principal, key },
            2 => ControlRequest::RecordOwner {
                owner: holder,
                principal,
                key,
            },
            3 => ControlRequest::OwnerErased {
                person: holder,
                principal,
                key,
            },
            _ => ControlRequest::AcceptDiff {
                proposal: self.diff.proposal,
                content: self.diff.content.clone(),
                principal,
                key,
            },
        };
        Some(Request {
            actor: self.actor.clone(),
            body: asked.to_bytes().ok()?,
        })
    }
}

/// What every transition of a control actor's run is held to.
#[derive(Debug, Default)]
pub struct Watch {
    /// What each body asked of an actor was answered, until a script reads it.
    pub answers: BTreeMap<Vec<u8>, Vec<u8>>,
    /// What each actor's handlers began on that no caller sent it, which another actor's send brought.
    pub from_actors: BTreeMap<String, BTreeSet<Vec<u8>>>,
    called: BTreeSet<(String, Vec<u8>)>,
    unread: BTreeSet<(u64, String)>,
    pub work: Option<Work>,
}

impl Scenario for Watch {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.work.as_mut().and_then(|work| work.draw(rng))
    }
    fn heard(&mut self, event: &Event, _: &SimWorld<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, reply, .. } => {
                self.answers.insert(body.clone(), reply.clone());
            }
            Event::Called { actor, body } => {
                self.called.insert((actor.clone(), body.clone()));
            }
            Event::Started { actor, body, .. } if !self.called.contains(&(actor.clone(), body.clone())) => {
                let brought = self.from_actors.entry(actor.clone()).or_default();
                brought.insert(body.clone());
            }
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone()))
                && let Some(rows) = node.rows(&actor, LOG_PREFIX)?
            {
                self.unread.remove(&(node.id(), actor.clone()));
                let read = |(_, row): &(Vec<u8>, Vec<u8>)| CommitRecord::from_row(row);
                let commits: Vec<CommitRecord> = rows
                    .iter()
                    .map(read)
                    .collect::<Result<_, _>>()
                    .map_err(|why| format!("a row of {actor}'s log does not read: {}", why.0))?;
                hold(&actor, &commits)?;
            }
        }
        Ok(())
    }
}

/// A proposal's permission diff, which only an owner accepts.
#[derive(Clone, Debug)]
pub struct Diff {
    pub proposal: u64,
    pub content: String,
}

/// What the second simulator's nodes serve, and the faults its run draws from.
pub struct Serves {
    pub bundle: HeldBundle,
    pub faults: Vec<FaultKind>,
}

/// The second simulator: one app's control actor, and the shell that moves bytes to it.
pub struct Control {
    pub sim: Sim<ServedMachine>,
    pub watch: Watch,
    /// The control actor this run's asks go to.
    pub actor: String,
    turns: Schedule,
    keys: u64,
}

impl Control {
    fn start(seed: u64, installed: &Installed, serving: Serves) -> Result<Self, Stop> {
        let apps = installed.more.iter().chain([&installed.app]);
        let options = Options {
            steps: TRANSITIONS,
            apps: apps.map(|app| (app.control.clone(), serving.bundle.clone())).collect(),
            faults: serving.faults,
            ..Options::default()
        };
        let mut watch = Watch::default();
        let sim = Sim::<ServedMachine>::start(seed, options, &mut watch)?;
        Ok(Self {
            sim,
            watch,
            actor: installed.app.control.clone(),
            turns: Schedule::stream(seed, "owners"),
            keys: 0,
        })
    }

    pub fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    pub fn up(&self) -> Vec<u64> {
        let world = self.sim.world();
        world.nodes().iter().map(NodeView::id).collect()
    }

    /// The node that holds this control actor.
    pub fn holder(&self) -> Result<Option<u64>, Stop> {
        self.holder_of(&self.actor)
    }

    /// The node that holds this actor, whose copy of its log is the longest.
    pub fn holder_of(&self, actor: &str) -> Result<Option<u64>, Stop> {
        let world = self.sim.world();
        let mut best = None;
        for node in world.nodes() {
            if node.ready(actor) {
                let held = node.rows(actor, LOG_PREFIX)?.map_or(0, |rows| rows.len());
                if best.is_none_or(|(most, _)| held >= most) {
                    best = Some((held, node.id()));
                }
            }
        }
        Ok(best.map(|(_, node)| node))
    }

    fn holder_dies(&mut self) -> Result<(), Stop> {
        let Some(holder) = self.holder()? else {
            return Ok(());
        };
        let others: Vec<u64> = self.up().into_iter().filter(|node| *node != holder).collect();
        self.sim.apply(Step::Crash(holder), &mut self.watch)?;
        self.sim.pass(LEASE_PASSED_MS, &others, &mut self.watch)?;
        self.sim.apply(Step::Boot(holder), &mut self.watch)?;
        self.sim.drive(&mut self.watch, |_| true, |_| false)?;
        Ok(())
    }

    /// One ask of this actor, from this node if one is named and otherwise from one the seed draws, sent again as it
    /// was if time has to pass. It comes back with what the actor answered, and with nothing if it never did.
    pub fn answer_of(&mut self, from: Option<u64>, actor: &str, body: &[u8]) -> Result<Option<Vec<u8>>, Stop> {
        self.watch.answers.remove(body);
        for _ in 0..ATTEMPTS {
            let up = self.up();
            let drawn = up.get(self.turns.choose(up.len().max(1))).copied();
            if let Some(from) = from.or(drawn) {
                self.sim.send(from, actor, body, &mut self.watch)?;
            }
            self.sim.drive(&mut self.watch, |_| true, |_| false)?;
            if !self.watch.answers.contains_key(body) {
                self.sim.pass(LEASE_PASSED_MS, &up, &mut self.watch)?;
            }
            if let Some(reply) = self.watch.answers.remove(body) {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }

    /// One ask, sent again as it was if time has to pass.
    fn ask_now(&mut self, request: &ControlRequest) -> Result<ControlReply, Stop> {
        let body = request.to_bytes()?;
        let actor = self.actor.clone();
        match self.answer_of(None, &actor, &body)? {
            Some(reply) => Ok(ControlReply::from_bytes(&reply)?),
            None => Err(format!("{request:?} was never answered").into()),
        }
    }

    /// One ask, and the seed says if the actor's holder just died.
    pub fn ask(&mut self, request: &ControlRequest) -> Result<ControlReply, Stop> {
        if self.turns.choose(REPLACED_ONE_IN) == 0 {
            self.holder_dies()?;
        }
        self.ask_now(request)
    }

    /// This control actor's log, as its holder has it.
    pub fn log(&mut self) -> Result<Vec<CommitRecord>, Stop> {
        self.ask_now(&ControlRequest::Pointer)?;
        self.log_held(&self.actor)
    }

    /// This actor's log as the node that holds it has it, with nothing asked of it. It must have just answered.
    pub fn log_held(&self, actor: &str) -> Result<Vec<CommitRecord>, Stop> {
        let Some(holder) = self.holder_of(actor)? else {
            return Err(format!("{actor} answered and no node holds it").into());
        };
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|node| node.id() == holder)
            .map(|node| node.rows(actor, LOG_PREFIX))
            .transpose()?
            .flatten()
            .unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    pub fn owners(&mut self) -> Result<BTreeSet<OpaqueId>, Stop> {
        Ok(owners_in(&self.log()?).into_iter().collect())
    }

    /// The current owners must be just these.
    pub fn owners_are(&mut self, wanted: &[&Principal]) -> Result<(), Stop> {
        let wanted: BTreeSet<OpaqueId> = wanted.iter().map(|who| who.id().clone()).collect();
        let owners = self.owners()?;
        if owners == wanted {
            Ok(())
        } else {
            Err(format!("the owners are {owners:?}, and must be {wanted:?}").into())
        }
    }

    /// This must commit, and comes back with its position.
    pub fn committed(&mut self, request: &ControlRequest, what: &str) -> Result<u64, Stop> {
        match self.ask(request)? {
            ControlReply::Committed { position } => Ok(position),
            other => Err(format!("{what} must commit, and it answered {other:?}").into()),
        }
    }

    /// This must be refused, leaving the log and the owners as they were, and comes back with why.
    pub fn refused(&mut self, request: &ControlRequest, what: &str) -> Result<ControlRefusal, Stop> {
        let before = self.log()?;
        let reply = self.ask(request)?;
        let ControlReply::Refused { reason } = reply else {
            return Err(format!("{what} must be refused, and it answered {reply:?}").into());
        };
        let after = self.log()?;
        if after.len() != before.len() {
            return Err(format!(
                "{what} was refused, and took the log from {} rows to {}",
                before.len(),
                after.len()
            )
            .into());
        }
        Ok(reason)
    }

    /// This must commit once: asked again under its key it answers the first receipt, and adds no row.
    pub fn committed_once(&mut self, request: &ControlRequest, what: &str) -> Result<u64, Stop> {
        let position = self.committed(request, what)?;
        let rows = self.log()?.len();
        let again = self.committed(request, &format!("{what}, asked again"))?;
        let now = self.log()?.len();
        if again == position && now == rows {
            Ok(position)
        } else {
            Err(format!(
                "{what} asked again answered {again} after {position}, and took the log from {rows} rows to {now}"
            )
            .into())
        }
    }

    /// Delivers what the tenant's log told this actor, and each must be one move however often it comes.
    pub fn hears(&mut self, app: &OneApp) -> Result<(), Stop> {
        self.actor.clone_from(&app.control);
        if app.news.is_empty() {
            return Err(format!(
                "app {:?} was made, and its tenant's log told its control actor nothing",
                app.id
            )
            .into());
        }
        for news in &app.news {
            self.committed_once(news, "what the tenant's log told the control actor")?;
        }
        Ok(())
    }

    pub fn give_owner(&mut self, holder: &Principal, by: &Principal) -> ControlRequest {
        ControlRequest::Give {
            grant: GrantAsked::of(holder.id().clone(), Grantable::Ownership),
            principal: by.clone(),
            key: self.key(),
        }
    }

    pub fn give(&mut self, holder: &Principal, gives: Grantable, by: &Principal) -> ControlRequest {
        ControlRequest::Give {
            grant: GrantAsked::of(holder.id().clone(), gives),
            principal: by.clone(),
            key: self.key(),
        }
    }

    pub fn take_owner(&mut self, holder: &Principal, by: &Principal) -> ControlRequest {
        ControlRequest::Take {
            grant: GrantAsked::of(holder.id().clone(), Grantable::Ownership),
            principal: by.clone(),
            key: self.key(),
        }
    }

    pub fn record_owner(&mut self, owner: &Principal, by: &Principal) -> ControlRequest {
        ControlRequest::RecordOwner {
            owner: owner.id().clone(),
            principal: by.clone(),
            key: self.key(),
        }
    }

    pub fn erased(&mut self, person: &Principal, by: &Principal) -> ControlRequest {
        ControlRequest::OwnerErased {
            person: person.id().clone(),
            principal: by.clone(),
            key: self.key(),
        }
    }

    pub fn accept(&mut self, diff: &Diff, by: &Principal) -> ControlRequest {
        ControlRequest::AcceptDiff {
            proposal: diff.proposal,
            content: diff.content.clone(),
            principal: by.clone(),
            key: self.key(),
        }
    }

    /// A version waiting for an owner: proposed by a person and admitted, so what is left of it is the owner's yes. A
    /// holder replaced before its end comes has ended that admission unknown (S-EVOLVE-03), and that person proposes
    /// again. Any other end of it is a failure, and so is never getting one admitted.
    pub fn a_diff(&mut self, by: &Principal) -> Result<Diff, Stop> {
        for _ in 0..ATTEMPTS {
            let propose = ControlRequest::Propose {
                bundle: SECOND.to_owned(),
                parent: FIRST.to_owned(),
                principal: by.clone(),
                key: self.key(),
            };
            let ControlReply::Proposed { position } = self.ask(&propose)? else {
                return Err("a person's proposal was not journaled".into());
            };
            let end = ControlRequest::EndAdmission {
                proposal: position,
                verdict: verdict_admitting(SECOND),
            };
            match self.ask_now(&end)? {
                ControlReply::Admission {
                    outcome: AdmissionOutcome::Admitted,
                } => {
                    return Ok(Diff {
                        proposal: position,
                        content: SECOND.to_owned(),
                    });
                }
                ControlReply::Admission {
                    outcome: AdmissionOutcome::Unknown,
                } => {}
                other => return Err(format!("a verdict admitting {SECOND} ended its admission {other:?}").into()),
            }
        }
        Err(format!("{ATTEMPTS} proposals of {SECOND} each ended their admission unknown").into())
    }

    /// Everything only an owner may do is refused for this caller, and the owners stay as they were.
    pub fn may_do_nothing(&mut self, who: &Principal, diff: &Diff, what: &str) -> Result<(), Stop> {
        let owners = self.owners()?;
        let accept = self.accept(diff, who);
        self.refused(&accept, &format!("{what} accepting a diff"))?;
        let raise = self.give_owner(who, who);
        self.refused(&raise, &format!("{what} giving itself ownership"))?;
        for owner in &owners {
            let remove = ControlRequest::Take {
                grant: GrantAsked::of(owner.clone(), Grantable::Ownership),
                principal: who.clone(),
                key: self.key(),
            };
            self.refused(&remove, &format!("{what} taking ownership from {owner:?}"))?;
        }
        let now = self.owners()?;
        if now == owners {
            Ok(())
        } else {
            Err(format!("{what} moved the owners from {owners:?} to {now:?}").into())
        }
    }

    /// The rest of the run under the seed's faults, with these moves going on through it. The faults end with every
    /// node up, and leases left behind run out.
    pub fn under_faults_with(&mut self, work: Work) -> Result<(), Stop> {
        self.watch.work = Some(work);
        self.sim.run(&mut self.watch)?;
        self.watch.work = None;
        self.sim.quiet(&mut self.watch)?;
        self.sim.drive(&mut self.watch, |_| true, |_| false)?;
        Ok(())
    }
}

fn ending_of(trace: String, stop: Stop) -> Ending {
    match stop {
        Stop::Said(said) => Ending::failed(trace, said),
        Stop::Sim(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// A run: the first simulator's script against a tenant's log, then the second's against what it left.
pub fn scenario(
    seed: u64,
    platform: impl FnOnce(&mut World<PlatformMachine>, &CallerDoor, u64) -> Result<Installed, Stop>,
    control: impl FnOnce(&mut Control, &Installed) -> Result<(), Stop>,
) -> Ending {
    let serving = Serves {
        bundle: bundle(),
        faults: Options::default().faults,
    };
    scenario_serving(seed, serving, platform, control)
}

/// As [`scenario`], with the second simulator's nodes serving this.
pub fn scenario_serving(
    seed: u64,
    serving: Serves,
    platform: impl FnOnce(&mut World<PlatformMachine>, &CallerDoor, u64) -> Result<Installed, Stop>,
    control: impl FnOnce(&mut Control, &Installed) -> Result<(), Stop>,
) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let made = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| platform(world, &door, seed));
    let installed = match made {
        Ok(installed) => installed,
        Err(ending) => return ending,
    };
    let mut run = match Control::start(seed, &installed, serving) {
        Ok(run) => run,
        Err(stop) => return ending_of(String::new(), stop),
    };
    let went = control(&mut run, &installed);
    let trace = run.sim.trace_hash();
    match went {
        Ok(()) => {
            traces.push(trace);
            Ending::passed(folded(&traces))
        }
        Err(stop) => ending_of(trace, stop),
    }
}
