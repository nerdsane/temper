//! covers = ["S-AUTH-01"]
//! route = "dst"
//!
//! A move's commit names a principal whose link to a person sits in an identity record in their tenant's log, sealed
//! under that person's key (S-AUTH-01). That record is made the first time the door verifies the person in that
//! tenant, and not only with a first app (decision 163). Cara, who has made no app, makes a parcel on Ann's: her
//! tenant's log then holds one identity record of the id her move's commit names, and it opens to her subject, so Ann
//! can give her ownership by that subject. Her first move asked the log one thing more than Ann's move does, and her
//! later requests ask it nothing more. Eve's first two moves go out at once, each at its own ask, a holder dying as
//! the seed likes, and the log makes one record of her. Under the seed's faults Dan's first moves, retried as they
//! come, make one record of him.
use super::world::{Cast, Holds, Stop, Work, World, at, goes, json_of, parcels_bundle, ran, shown, text_at};
use crate::Ending;
use crate::read_first_path::{Claims, Issuer, Marks, bind_body};
use std::collections::BTreeMap;
use temper_api::{ApiAnswer, ApiRequest, Asking, Turn};
use temper_check::gate::bundle_hash;
use temper_ir::json::Json;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::caller::CallerDoor;
use temper_kernel::commit::CommitRecord;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformRequest, field, tenant_in};
use temper_kernel::seal::KeyMaterial;
use temper_sim::{Event, NodeView, Scenario, Schedule, Step, World as SimWorld};

const ANN: &str = "subject-ann";
const CARA: &str = "subject-cara";
const EVE: &str = "subject-eve";
const DAN: &str = "subject-dan";
const AUDIENCE: &str = "records";
/// Past the longest lease a seed can draw, as the world's own asks wait.
const LEASE_PASSED_MS: u64 = 25_000;
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 4;
/// One ask in this many finds its actor's holder has just died.
const REPLACED_ONE_IN: usize = 8;
/// More turns than any request here takes.
const MOST_ROUNDS: usize = 64;
/// How many of Dan's first moves go under the seed's faults.
const DANS_MOVES: u64 = 4;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in these scenarios is a name")
}

/// What the simulator answered each body this script sent itself.
#[derive(Default)]
struct Ears {
    heard: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Scenario for Ears {
    fn heard(&mut self, event: &Event, _world: &SimWorld<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event {
            self.heard.insert(body.clone(), reply.clone());
        }
        Ok(())
    }
}

/// One request this script moves on itself: every ask the API made of it, and how it was answered.
struct Flight {
    turn: Option<Turn>,
    asked: Vec<(String, Option<PlatformAction>)>,
    answer: Option<ApiAnswer>,
}

impl Flight {
    /// What it asked of platform logs, by log and action, in order.
    fn of_platform_logs(&self, logs: &[&str]) -> Vec<(String, Option<PlatformAction>)> {
        let asked = self.asked.iter().filter(|(actor, _)| logs.contains(&actor.as_str()));
        asked.cloned().collect()
    }

    fn records_asked(&self) -> usize {
        let record = Some(PlatformAction::RecordIdentity);
        self.asked.iter().filter(|(_, action)| *action == record).count()
    }

    fn answered(&self, what: &str) -> Result<&ApiAnswer, Stop> {
        let answer = self.answer.as_ref();
        answer.ok_or_else(|| Stop::from(format!("{what} came to no answer")))
    }
}

/// What each ask sent together came back with, if anything did.
type Replies = Vec<Option<Vec<u8>>>;

/// The run's own stepping: a schedule for holder deaths and which node sends, and what it heard.
struct Stepping {
    turns: Schedule,
    ears: Ears,
}

fn up(world: &World) -> Vec<u64> {
    world.sim.world().nodes().iter().map(NodeView::id).collect()
}

/// The node that holds this actor, whose copy of its log is the longest.
fn holder_of(world: &World, actor: &str) -> Result<Option<u64>, Stop> {
    let mut best = None;
    for node in world.sim.world().nodes() {
        if node.ready(actor) {
            let rows = node.rows(actor, LOG_PREFIX).map_err(Stop::Said)?;
            let held = rows.map_or(0, |rows| rows.len());
            if best.is_none_or(|(most, _)| held >= most) {
                best = Some((held, node.id()));
            }
        }
    }
    Ok(best.map(|(_, node)| node))
}

impl Stepping {
    fn new(seed: u64) -> Self {
        Self {
            turns: Schedule::stream(seed, "a-first-move-records-the-mover"),
            ears: Ears::default(),
        }
    }

    /// The holder dies, its lease runs out on the others, and it comes back.
    fn holder_dies(&mut self, world: &mut World, actor: &str) -> Result<(), Stop> {
        let Some(holder) = holder_of(world, actor)? else {
            return Ok(());
        };
        let others: Vec<u64> = up(world).into_iter().filter(|node| *node != holder).collect();
        world.sim.apply(Step::Crash(holder), &mut self.ears)?;
        world.sim.pass(LEASE_PASSED_MS, &others, &mut self.ears)?;
        world.sim.apply(Step::Boot(holder), &mut self.ears)?;
        world.sim.drive(&mut self.ears, |_| true, |_| false)?;
        Ok(())
    }

    /// Each of these asks sent together, from a node the seed picks, a holder dying first as the seed likes if `deaths`
    /// says so, and each sent again as it was, with time passing, until it is answered or has been sent as often as any
    /// ask is.
    fn asked_together(&mut self, world: &mut World, out: &[Asking], deaths: bool) -> Result<Replies, Stop> {
        let mut replies: Replies = vec![None; out.len()];
        for asking in out {
            self.ears.heard.remove(&asking.body);
        }
        for _ in 0..ATTEMPTS {
            for (at, asking) in out.iter().enumerate() {
                if replies[at].is_some() {
                    continue;
                }
                if deaths && self.turns.choose(REPLACED_ONE_IN) == 0 {
                    self.holder_dies(world, &asking.actor)?;
                }
                let nodes = up(world);
                if let Some(from) = nodes.get(self.turns.choose(nodes.len().max(1))).copied() {
                    world.sim.send(from, &asking.actor, &asking.body, &mut self.ears)?;
                }
            }
            world.sim.drive(&mut self.ears, |_| true, |_| false)?;
            self.take(out, &mut replies);
            if replies.iter().all(Option::is_some) {
                break;
            }
            let nodes = up(world);
            world.sim.pass(LEASE_PASSED_MS, &nodes, &mut self.ears)?;
            self.take(out, &mut replies);
            if replies.iter().all(Option::is_some) {
                break;
            }
        }
        Ok(replies)
    }

    fn take(&self, out: &[Asking], replies: &mut [Option<Vec<u8>>]) {
        for (asking, reply) in out.iter().zip(replies.iter_mut()) {
            if reply.is_none() {
                *reply = self.ears.heard.get(&asking.body).cloned();
            }
        }
    }

    /// These requests, all out at once, each one ask at a time and every one's ask in each round before the next: two
    /// first requests of one person both read their standing before either asks for their record.
    fn at_once(&mut self, world: &mut World, requests: &[ApiRequest], deaths: bool) -> Result<Vec<Flight>, Stop> {
        let mut flights: Vec<Flight> = requests
            .iter()
            .map(|request| Flight {
                turn: Some(world.turn_of(request)),
                asked: Vec::new(),
                answer: None,
            })
            .collect();
        for _ in 0..MOST_ROUNDS {
            let mut out = Vec::new();
            for (at, flight) in flights.iter_mut().enumerate() {
                match flight.turn.take() {
                    Some(Turn::Ask(asking)) => {
                        let action = PlatformRequest::from_bytes(&asking.body).ok().map(|asked| asked.action);
                        flight.asked.push((asking.actor.clone(), action));
                        out.push((at, asking));
                    }
                    Some(Turn::Done(answer)) => flight.answer = Some(answer),
                    Some(Turn::Admit(_)) => return Err("a move asked the install gate".into()),
                    None => {}
                }
            }
            if out.is_empty() {
                return Ok(flights);
            }
            let (ats, askings): (Vec<usize>, Vec<Asking>) = out.into_iter().unzip();
            let replies = self.asked_together(world, &askings, deaths)?;
            for ((at, asking), reply) in ats.into_iter().zip(askings).zip(replies) {
                let now_ms = world.now_ms();
                flights[at].turn = Some(world.api().heard(asking, reply.as_deref(), now_ms));
            }
        }
        Err("a request asked more than any takes".into())
    }

    /// One request, a holder dying as the seed likes.
    fn one(&mut self, world: &mut World, request: &ApiRequest) -> Result<Flight, Stop> {
        let mut flights = self.at_once(world, std::slice::from_ref(request), true)?;
        flights.pop().ok_or_else(|| Stop::from("a request came to no flight"))
    }

    /// One request with no holder dying, so what it asked stays held where it was answered, as a read of rows needs.
    fn quietly(&mut self, world: &mut World, request: &ApiRequest) -> Result<Flight, Stop> {
        let mut flights = self.at_once(world, std::slice::from_ref(request), false)?;
        flights.pop().ok_or_else(|| Stop::from("a request came to no flight"))
    }
}

/// The door this run's API holds, under the same root key, which the world draws from the seed as its shell does.
fn door_of(seed: u64) -> CallerDoor {
    let mut keys = Schedule::stream(seed, "cluster-root-key");
    let mut bytes = [0; 32];
    for byte in &mut bytes {
        *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
    }
    CallerDoor::new(KeyMaterial::from_bytes(bytes))
}

/// The commits of an actor's log, as its longest copy holds them.
fn commits_of(world: &World, actor: &str) -> Result<Vec<CommitRecord>, Stop> {
    let copies = world.copies_of_log(actor)?;
    let longest = copies.into_iter().max_by_key(Vec::len).unwrap_or_default();
    let mut commits = Vec::new();
    for link in &longest {
        let commit = CommitRecord::from_row(&link.sealed).map_err(|why| format!("a row does not read: {why:?}"))?;
        commits.push(commit);
    }
    Ok(commits)
}

/// The commit at this position of an actor's log, as a copy of it holds it.
fn commit_at(world: &World, actor: &str, position: u64) -> Result<CommitRecord, Stop> {
    for copy in world.copies_of_log(actor)? {
        if let Some(link) = copy.iter().find(|link| link.position == position) {
            let commit = CommitRecord::from_row(&link.sealed);
            return commit.map_err(|why| Stop::from(format!("a row does not read: {why:?}")));
        }
    }
    Err(format!("no copy of {actor}'s log holds its position {position}").into())
}

/// A move that went through: the actor and position its receipt names, and a read of its record by its app's owner.
struct Moved {
    label: String,
    actor: String,
    position: u64,
    read: ApiRequest,
}

fn moved(world: &World, cast: &Cast, answer: &ApiAnswer, label: &str) -> Result<Moved, Stop> {
    goes(answer, &format!("the move that made {label}"))?;
    let json = json_of(answer).ok_or_else(|| format!("a receipt holds no JSON: {}", shown(answer)))?;
    let (Some(Json::Text(actor)), Some(Json::Number(position))) = (at(&json, "actor"), at(&json, "position")) else {
        return Err(format!("a receipt names no actor and position: {}", shown(answer)).into());
    };
    let position = position
        .to_decimal()
        .parse()
        .map_err(|_| format!("a receipt's position: {}", shown(answer)))?;
    Ok(Moved {
        label: label.to_owned(),
        actor: actor.clone(),
        position,
        read: world.get(&cast.path(&format!("/tdata/Parcel('{label}')")), Some(&cast.ann)),
    })
}

/// The sealed subject of each identity record the tenant's log made of this id.
fn records_of(world: &World, log: &str, id: &OpaqueId) -> Result<Vec<String>, Stop> {
    let mut sealed = Vec::new();
    for commit in commits_of(world, log)? {
        if commit.action.as_str() != PlatformAction::RecordIdentity.word() {
            continue;
        }
        for written in &commit.written {
            if written.record.as_str() == "identity" && written.id == *id {
                match written.fields.get(&name(field::SEALED_SUBJECT)) {
                    Some(Value::Text(text)) => sealed.push(text.as_str().to_owned()),
                    other => return Err(format!("an identity record of {id} seals {other:?}").into()),
                }
            }
        }
    }
    Ok(sealed)
}

/// Where a tenant's people are known, and who they are.
struct Site {
    tenant: String,
    log: String,
    door: CallerDoor,
}

impl Site {
    /// The person a move's commit names has exactly one identity record in their tenant's log, which opens to them. A
    /// read of the move's record, with no holder dying, first makes a node hold its log and the tenant's, whose rows
    /// are read where they are held.
    fn knows(
        &self,
        world: &mut World,
        stepping: &mut Stepping,
        made: &Moved,
        (subject, who): (&str, &str),
    ) -> Result<OpaqueId, Stop> {
        let label = &made.label;
        let read = stepping.quietly(world, &made.read)?;
        goes(
            read.answered("a read of the record")?,
            &format!("ann's read of {label}"),
        )?;
        let principal = commit_at(world, &made.actor, made.position)?.principal;
        if principal.kind() != CallerKind::Person {
            return Err(format!("{who}'s move {label} was made as {principal:?}").into());
        }
        let id = principal.id().clone();
        let sealed = records_of(world, &self.log, &id)?;
        let [one] = sealed.as_slice() else {
            return Err(format!(
                "{who} made {label} on another's app, and that move's commit names {id}, of whom the tenant's log \
                 holds {} identity records, not one",
                sealed.len()
            )
            .into());
        };
        let tenant = tenant_in(&Value::Text(self.tenant.clone().into())).ok_or("a tenant's answer names no id")?;
        let opened = self.door.subject_in(tenant, &id, one);
        if opened.as_deref() != Some(subject.as_bytes()) {
            return Err(format!("{who}'s identity record opens to {opened:?}, not to {who}'s subject").into());
        }
        Ok(id)
    }
}

/// A parcel this credential makes.
fn make(world: &mut World, cast: &Cast, credential: &str, label: &str) -> ApiRequest {
    let path = cast.path(&format!("/tdata/Parcel('{label}')/App.make"));
    let body = format!(r#"{{"label":"{label}","kind":"Box","weight":1}}"#);
    world.post(&path, Some(credential), &body)
}

/// A move under the seed's faults goes through, or nothing could say.
fn goes_or_an_outage() -> Holds {
    Box::new(|answer| {
        let says = text_at(answer, "code");
        if answer.status == 200 || matches!(says.as_deref(), Some("unavailable" | "unknown")) {
            return Ok(());
        }
        Err(format!("a first move under faults: {}", shown(answer)))
    })
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let (answer, platform) = world.a_tenant()?;
    goes(&answer, "a tenant")?;
    let tenant = text_at(&answer, "tenant").ok_or("a new tenant's answer names none")?;
    let log = text_at(&answer, "log").ok_or("a new tenant's answer names no log")?;
    let issuer = Issuer::drawn(seed, "https://a.example/site", 1);
    let binding = world.post(
        &format!("/tenants/{tenant}/issuers"),
        Some(&platform),
        &bind_body(&issuer, AUDIENCE, Marks::PEOPLE),
    );
    goes(&world.http(&binding)?, "a binding")?;
    let now = world.now_ms();
    let [ann, cara, eve, dan] = [ANN, CARA, EVE, DAN].map(|subject| issuer.signed(&Claims::of(AUDIENCE, subject, now)));
    let made = world.post("/apps", Some(&ann), r#"{"readable_name":"parcels"}"#);
    let answer = world.http(&made)?;
    goes(&answer, "ann's app")?;
    let app = text_at(&answer, "app").ok_or("a new app's answer names none")?;
    let cast = Cast {
        ann: ann.clone(),
        cara: cara.clone(),
        bea: dan.clone(),
        app,
        hash: bundle_hash(parcels_bundle().as_bytes()),
    };
    world.deploy(&cast)?;
    let site = Site {
        tenant,
        log: log.clone(),
        door: door_of(seed),
    };
    let logs = [CLUSTER_LOG, log.as_str()];
    let mut stepping = Stepping::new(seed);

    // Ann made the app, so her record is there: what her move asks of the platform logs is what a known person's does.
    let request = make(world, &cast, &ann, "a1");
    let anns = stepping.one(world, &request)?;
    let a1 = moved(world, &cast, anns.answered("ann's move")?, "a1")?;
    let known = anns.of_platform_logs(&logs);

    // Cara has made no app. Her move goes through, and the person it names is known, as her.
    let request = make(world, &cast, &cara, "c1");
    let first = stepping.one(world, &request)?;
    let c1 = moved(world, &cast, first.answered("cara's first move")?, "c1")?;
    site.knows(world, &mut stepping, &c1, (CARA, "cara"))?;
    let mut asked = first.of_platform_logs(&logs);
    asked.retain(|(_, action)| *action != Some(PlatformAction::RecordIdentity));
    if first.records_asked() != 1 || asked != known {
        return Err(format!(
            "cara's first move asked the platform logs {:?}, and a known person's asks {known:?} and one record",
            first.asked
        )
        .into());
    }

    // Ann can name her by her subject, as the person she is.
    let grant = world.post(
        &cast.path("/grants"),
        Some(&ann),
        &format!(r#"{{"subject":"{CARA}","ownership":true}}"#),
    );
    goes(&world.http(&grant)?, "ann's grant of ownership to cara, by her subject")?;

    // From here on she costs the platform logs nothing more than anyone known does, and nothing is recorded again.
    let request = make(world, &cast, &cara, "c2");
    let later = stepping.one(world, &request)?;
    let c2 = moved(world, &cast, later.answered("cara's later move")?, "c2")?;
    let read = world.get(&cast.path("/tdata/Parcel('c1')"), Some(&cara));
    let reading = stepping.one(world, &read)?;
    goes(reading.answered("cara's read")?, "cara's read of her parcel")?;
    if later.of_platform_logs(&logs) != known || reading.records_asked() != 0 {
        return Err(format!(
            "cara is known, and her later move asked {:?} and her read {:?}",
            later.asked, reading.asked
        )
        .into());
    }
    site.knows(world, &mut stepping, &c2, (CARA, "cara"))?;

    // Eve's first two moves go out at once: each reads her standing before either asks, and the log makes one record.
    let both = [make(world, &cast, &eve, "e1"), make(world, &cast, &eve, "e2")];
    let flights = stepping.at_once(world, &both, true)?;
    let mut eves = Vec::new();
    for (flight, label) in flights.iter().zip(["e1", "e2"]) {
        eves.push(moved(world, &cast, flight.answered(label)?, label)?);
        if flight.records_asked() != 1 {
            return Err(format!("eve's {label} went out beside another and asked {:?}", flight.asked).into());
        }
    }
    let mut ids = Vec::new();
    for one in &eves {
        ids.push(site.knows(world, &mut stepping, one, (EVE, "eve"))?);
    }
    if ids.first() != ids.last() {
        return Err(format!("eve's two first moves name two people: {ids:?}").into());
    }

    // Under the seed's faults, Dan's first moves, each retried as the shell does, then one more once they are over.
    let mut work = Vec::new();
    for at in 0..DANS_MOVES {
        work.push(Work {
            request: make(world, &cast, &dan, &format!("d{at}")),
            holds: goes_or_an_outage(),
        });
        work.push(Work {
            request: make(world, &cast, &cara, &format!("c-under-faults-{at}")),
            holds: goes_or_an_outage(),
        });
    }
    world.under_faults(work)?;
    let request = make(world, &cast, &dan, "d-last");
    let answer = world.http(&request)?;
    let last = moved(world, &cast, &answer, "d-last")?;
    let e1 = eves.first().ok_or("eve made no move")?;
    for (one, who) in [
        (&last, (DAN, "dan")),
        (&c1, (CARA, "cara")),
        (e1, (EVE, "eve")),
        (&a1, (ANN, "ann")),
    ] {
        site.knows(world, &mut stepping, one, who)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, |world| script(world, seed))
}
