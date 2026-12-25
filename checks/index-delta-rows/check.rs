//! `checks/49-index-delta-rows` (S-READ-04, S-LOG-03): an index fed only what its actor wrote since the index last took
//! it holds what an index fed the actor's whole rows holds.
//!
//! On a world of 220 plays each priced with a long list (world.qnt, shared with `checks/49-large-actor-read`), through
//! the one generator, the one loader and the production machines under the app's own Cedar authorizer, fed as a node feeds
//! (`IndexFeed`): the record actor's answer to `rows_ask_of`, kept to the feed's type, handed to the index in one feed,
//! and the position its rows reached remembered for the next ask. A per-record-type index of Play and an app-wide one
//! are each fed by deltas, and a twin of each is fed the actor's whole rows after every write:
//! 1. Equivalence: after every write the two hold the same of every record, field for field, at the same source
//!    position for a record the write touched and never a later one for the rest (a whole feed restamps every copy),
//!    and what the Play index holds of each play says what the world holds of it.
//! 2. Small: the delta answer after a write to one play is under 1% of the Play-only whole answer, and a type-only ask
//!    leaves out every other type's records.
//! 3. A write that touches no Play leaves the Play delta answer holding no record; the index takes it, and the actor's
//!    reached position moves to the write's, so the next delta since it is taken, not refused.
//! 4. Refusal: an index that reflects the actor behind where a delta starts refuses it, naming the actor, and holds
//!    none of it; the actor's whole rows bring it level, and the delta after that is taken.
//!
//! Exit 1 means a promise is broken; anything else that stops this is no finding, and exits 2.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Caps, DESTINATION_DEADLINE_CEILING, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::index::{
    ListAsked, ListReply, ListedRow, RowsAnswer, feed_of, refused_of, rows_ask, rows_ask_of, rows_reached,
};
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::policy::Authority;
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

const WORLD: &str = include_str!("../large-actor-read/world.qnt");
/// How many plays the world holds, each priced with a list this long, so that one play is under 1% of the world's rows.
const PLAYS: usize = 220;
const LONG: usize = 2_000;
const COMMIT: &[u8] = b"commit/";
const TENANT: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002";
/// The record actor's bare name, as the authorizer names it (`<Set>-<id>`).
const WORLD_ACTOR: &str = "World-w";

struct Stopped(String);

impl From<MachineError> for Stopped {
    fn from(why: MachineError) -> Self {
        Self(format!("{why:?}"))
    }
}

fn st<E: Debug>(why: E) -> Stopped {
    Stopped(format!("{why:?}"))
}

/// An actor's store in memory.
#[derive(Default, Clone)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let mut out = Vec::new();
        for (key, value) in self.rows.range(start.max(prefix).to_vec()..) {
            if !key.starts_with(prefix) || out.len() >= most {
                break;
            }
            out.push((key.clone(), value.clone()));
        }
        Ok(out)
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl Seam {
    /// The position in the key of the last row under the commit prefix.
    fn last_position(&self) -> u64 {
        let keys = self.rows.keys().filter(|key| key.starts_with(COMMIT));
        let positions = keys.filter_map(|key| std::str::from_utf8(&key[COMMIT.len()..]).ok()?.parse().ok());
        positions.max().unwrap_or(0)
    }
}

fn person() -> Principal {
    let id = OpaqueId::new("person".to_string());
    Principal::verified(CallerKind::Person, id.clone(), Some(id))
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

fn text(value: &str) -> Value {
    Value::Text(value.to_string().into())
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn loaded(text: &str) -> Result<App, Stopped> {
    let written = text.to_string();
    let files = [BundleFile {
        path: "world.qnt".to_string(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .map(|admitted| admitted.ir)
        .map_err(|why| Stopped(format!("the one loader refused it: {why:?}")))
}

/// An actor as the runtime holds it: a machine, started under its name, and its store.
struct Actor {
    machine: MoveMachine,
    seam: Seam,
}

impl Actor {
    fn started(app: &App, bare: &str) -> Result<Self, Stopped> {
        let serving = Serving {
            bundle: "a fixture's bundle".to_string(),
            control_position: 0,
        };
        let mut machine = MoveMachine::new(TransitionTable::new(app.clone()), serving)
            .under_policy(Box::new(CedarAuthorizer::new(app, POLICY_WORK.value())), Authority::default());
        let mut seam = Seam {
            now_ms: 1_000_000,
            ..Seam::default()
        };
        let running = mint_running(&format!("{TENANT}-{bare}")).map_err(st)?;
        machine.recovered(Some(&running), &mut seam).map_err(st)?;
        Ok(Self { machine, seam })
    }
}

/// The record actor, and the writes made to it.
struct World {
    actor: Actor,
    moves: usize,
    /// The records written since the indexes were last compared.
    written: Vec<String>,
}

impl World {
    fn applied(&mut self, set: &str, action: &str, record: &str, input: Vec<(String, Value)>) -> Result<u64, Stopped> {
        self.actor.seam.now_ms += 1_000;
        self.moves += 1;
        self.written.push(record.to_string());
        let request = MoveRequest {
            set: name(set)?,
            action: name(action)?,
            record: OpaqueId::new(record.to_string()),
            input,
            principal: person(),
            key: format!("move-{}", self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayNot,
            asked: None,
        };
        let reply = self.actor.machine.handle(&request.to_bytes()?, &mut self.actor.seam)?;
        let reply = MoveReply::from_bytes(&reply)?;
        if !matches!(reply, MoveReply::Applied { .. }) {
            return Err(Stopped(format!("{set} {record}'s {action} was not applied: {reply:?}")));
        }
        Ok(self.actor.seam.last_position())
    }

    fn part(&mut self, action: &str, part: String) -> Result<u64, Stopped> {
        self.written.push(format!("w.{part}"));
        self.applied("World", action, "w", vec![("part".to_string(), text(&part))])
    }

    /// A play priced with a list this long: the write that touches one play.
    fn price(&mut self, play: usize, long: usize) -> Result<u64, Stopped> {
        let at = self.moves as i128;
        let input = vec![
            ("ev_c".to_string(), int(at % 997)),
            ("win_bp".to_string(), int(at % 5000)),
            (
                "proj_p50_c".to_string(),
                Value::List((0..long as i128).map(|k| int(1_400_000 + at % 300 + k)).collect()),
            ),
            ("why".to_string(), text(&format!("{at:08}"))),
        ];
        self.applied("Play", "price", &format!("w.p{play}"), input)
    }

    /// A move of the world's own that writes no play.
    fn debate(&mut self) -> Result<u64, Stopped> {
        let at = self.moves;
        let input = vec![
            ("persona_sim".to_string(), text(&format!("debate {at}"))),
            (
                "debated_tickers".to_string(),
                Value::List(vec![text("NVDA"), text("AMD")]),
            ),
        ];
        self.applied("World", "debated", "w", input)
    }

    fn ask(&mut self, ask: &[u8]) -> Result<Vec<u8>, Stopped> {
        Ok(self.actor.machine.handle(ask, &mut self.actor.seam)?)
    }

    /// What the world holds of a record, read as any caller reads it.
    fn fields_of(&mut self, record: &Name, id: &str) -> Result<BTreeMap<Name, Value>, Stopped> {
        let asked = ReadRequest {
            record: record.clone(),
            id: OpaqueId::new(id.to_string()),
            principal: person(),
            under: 0,
        }
        .to_bytes()?;
        let held = self.ask(&asked)?;
        match read_outcome("", CallEnded::Replied(&held)) {
            ReadOutcome::Found { fields, .. } => Ok(fields),
            other => Err(Stopped(format!("the world read {record:?} {id} as {other:?}"))),
        }
    }
}

/// How an index's node asks the actor for rows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fed {
    /// Only what the actor wrote since its rows last got through, as the node asks (`rows_ask_of`).
    Delta,
    /// The actor's whole rows each time (`rows_ask`).
    Whole,
}

/// What one feed came to.
struct Feeding {
    /// The actor's answer's bytes.
    answer_bytes: usize,
    /// The position the actor's rows reached, if they ended it.
    reached: Option<u64>,
    /// The actors whose rows the index refused.
    refused: Vec<String>,
}

/// An index actor and its node's feed of it: the type it keeps, how it asks, and where its rows last got through.
struct Index {
    label: &'static str,
    actor: Actor,
    only: Option<Name>,
    how: Fed,
    fed_at: Option<u64>,
}

impl Index {
    fn new(app: &App, label: &'static str, bare: &str, only: Option<Name>, how: Fed) -> Result<Self, Stopped> {
        Ok(Self {
            label,
            actor: Actor::started(app, bare)?,
            only,
            how,
            fed_at: None,
        })
    }

    /// The ask this index's node sends the world now.
    fn ask(&self) -> Result<Vec<u8>, Stopped> {
        match self.how {
            Fed::Whole => Ok(rows_ask()),
            Fed::Delta => rows_ask_of(self.only.as_ref(), self.fed_at).map_err(st),
        }
    }

    /// The node's batch: ask the world, keep its answer to this feed's type, hand it to the index, and remember how far
    /// it got (`fed` in node_task.rs). `with` is an ask other than the one the node would send now.
    fn fed(&mut self, world: &mut World, with: Option<Vec<u8>>) -> Result<Feeding, Stopped> {
        let ask = match with {
            Some(ask) => ask,
            None => self.ask()?,
        };
        let answer = world.ask(&ask)?;
        let rows = RowsAnswer::read(&answer).ok_or_else(|| Stopped(format!("{} got no rows from the world", self.label)))?;
        let parts = rows.kept(self.only.as_ref(), Caps::Production);
        let body = feed_of(&parts).ok_or_else(|| Stopped(format!("{} had no feed to send", self.label)))?;
        let reply = self.actor.machine.handle(&body, &mut self.actor.seam)?;
        let refused = refused_of(&reply);
        let reached = rows_reached(&answer);
        if refused.iter().any(|actor| actor == WORLD_ACTOR) {
            self.fed_at = None;
        } else if reached.is_some() {
            self.fed_at = reached;
        }
        Ok(Feeding {
            answer_bytes: answer.len(),
            reached,
            refused,
        })
    }

    /// Every record of this type the index lists, page after page.
    fn listed(&mut self, record: &Name) -> Result<Vec<ListedRow>, Stopped> {
        let mut rows = Vec::new();
        let mut after = None;
        loop {
            let asked = ListAsked {
                principal: person(),
                record: record.clone(),
                filter: None,
                order: Vec::new(),
                top: 1_000_000,
                after: after.clone(),
                count: false,
                least: Vec::new(),
            };
            let reply = self.actor.machine.handle(&asked.to_bytes().map_err(st)?, &mut self.actor.seam)?;
            match ListReply::from_bytes(&reply).map_err(st)? {
                ListReply::Page { rows: page, next, .. } => {
                    rows.extend(page);
                    match next {
                        Some(next) => after = Some(next),
                        None => return Ok(rows),
                    }
                }
                other => return Err(Stopped(format!("{} listed {record:?} as {other:?}", self.label))),
            }
        }
    }
}

/// Names the first way two lists of one type differ, if they do: the record, its fields and its out-of-line fields
/// must be the same, and so must its source position (and chain head there) for a record in `touched`, which the batch
/// the delta index took wrote. A whole feed puts every copy at its actor's newest position and a delta feed only what it
/// carries, so the copy of a record no write touched is never at a later position in the delta index than in the other.
fn differ(one: &[ListedRow], other: &[ListedRow], touched: &[String]) -> Option<String> {
    if one.len() != other.len() {
        return Some(format!("{} records against {}", one.len(), other.len()));
    }
    for (a, b) in one.iter().zip(other) {
        let at = format!("{} {}", a.actor, a.id);
        if (&a.actor, &a.id, &a.fields, &a.omitted) != (&b.actor, &b.id, &b.fields, &b.omitted) {
            let field = a.fields.iter().find(|(key, value)| b.fields.get(*key) != Some(value)).map(|(key, _)| key.as_str());
            return Some(format!("{at} differs, in field {field:?} or in which fields are held"));
        }
        let same = if touched.contains(&a.id) {
            (a.position, &a.head) == (b.position, &b.head)
        } else {
            a.position <= b.position
        };
        if !same {
            return Some(format!(
                "{at} is at position {} against {} (written in this batch: {})",
                a.position,
                b.position,
                touched.contains(&a.id)
            ));
        }
    }
    None
}

/// After a write: every type's list of the indexes that took deltas is the list of their twins that took whole rows
/// (the app-wide ones, of all types), and the Play index says what the world holds of each play.
fn equivalent(
    when: &str,
    world: &mut World,
    touched: &[String],
    kinds: &[Name],
    play: &Name,
    pairs: [(&mut Index, &mut Index); 2],
    broken: &mut Vec<String>,
) -> Result<(), Stopped> {
    let [(delta_play, whole_play), (delta_all, whole_all)] = pairs;
    for record in std::slice::from_ref(play) {
        let (d, w) = (delta_play.listed(record)?, whole_play.listed(record)?);
        if let Some(why) = differ(&d, &w, touched) {
            broken.push(format!("{when}: the Play index fed deltas holds {record:?} otherwise than the one fed whole rows: {why}"));
        }
        if d.len() != PLAYS {
            broken.push(format!("{when}: the Play index fed deltas lists {} plays, not {PLAYS}", d.len()));
        }
        for row in &d {
            let held = world.fields_of(record, &row.id)?;
            let stale = row.fields.iter().find(|(key, value)| held.get(*key) != Some(*value));
            if let Some((key, _)) = stale {
                broken.push(format!("{when}: the Play index holds {} {}'s {key:?} otherwise than the world", row.actor, row.id));
                break;
            }
            if let Some(key) = held.keys().find(|key| !row.fields.contains_key(*key) && !row.omitted.contains(*key)) {
                broken.push(format!("{when}: the Play index holds {} {} without its {key:?}", row.actor, row.id));
                break;
            }
        }
    }
    for record in kinds {
        let (d, w) = (delta_all.listed(record)?, whole_all.listed(record)?);
        if let Some(why) = differ(&d, &w, touched) {
            broken.push(format!("{when}: the app-wide index fed deltas holds {record:?} otherwise than the one fed whole rows: {why}"));
        }
    }
    Ok(())
}

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(WORLD)?;
    let kinds: Vec<Name> = app.records.iter().map(|record| record.name.clone()).collect();
    let play = name("Play")?;
    let event = name("EventNode")?;
    let mut world = World {
        actor: Actor::started(&app, WORLD_ACTOR)?,
        moves: 0,
        written: Vec::new(),
    };
    world.applied("World", "open", "w", vec![("title".to_string(), text("AI compute"))])?;
    for at in 0..31 {
        world.part("add_event", format!("e{at}"))?;
    }
    for at in 0..PLAYS {
        world.part("propose_play", format!("p{at}"))?;
    }
    for at in 0..PLAYS {
        world.price(at, LONG)?;
    }
    let mut delta_play = Index::new(&app, "Play delta index", "index-Play", Some(play.clone()), Fed::Delta)?;
    let mut whole_play = Index::new(&app, "Play whole index", "index-Play", Some(play.clone()), Fed::Whole)?;
    let mut delta_all = Index::new(&app, "app-wide delta index", "index", None, Fed::Delta)?;
    let mut whole_all = Index::new(&app, "app-wide whole index", "index", None, Fed::Whole)?;
    let mut lagging = Index::new(&app, "Play lagging index", "index-Play", Some(play.clone()), Fed::Delta)?;

    // What each index is fed after a write, in the node's order.
    // The records the last feed's batch of writes touched.
    let mut batch: Vec<String>;
    macro_rules! feed_all {
        ($($index:expr),*) => {{
            let mut each = Vec::new();
            $(each.push($index.fed(&mut world, None)?);)*
            batch = std::mem::take(&mut world.written);
            each
        }};
    }
    macro_rules! level {
        ($when:expr) => {{
            equivalent(
                $when,
                &mut world,
                &batch,
                &kinds,
                &play,
                [(&mut delta_play, &mut whole_play), (&mut delta_all, &mut whole_all)],
                broken,
            )?
        }};
    }

    // The first feed of each is whole rows, since none has taken any.
    let first = feed_all!(delta_play, whole_play, delta_all, whole_all, lagging);
    for feeding in &first {
        if !feeding.refused.is_empty() {
            return Err(Stopped(format!("a first feed was refused: {:?}", feeding.refused)));
        }
    }
    level!("after the first feed");

    // 2. One write to one play.
    world.price(3, LONG)?;
    let fed = feed_all!(delta_play, whole_play, delta_all, whole_all, lagging);
    let whole = world.ask(&rows_ask())?.len();
    let whole_plays = world.ask(&rows_ask_of(Some(&play), None).map_err(st)?)?.len();
    let whole_events = world.ask(&rows_ask_of(Some(&event), None).map_err(st)?)?.len();
    let delta = fed[0].answer_bytes;
    println!(
        "index-delta-rows: one play written: the Play delta answer is {delta} bytes; the whole Play answer {whole_plays}, \
         the whole answer {whole}, the whole EventNode answer {whole_events}"
    );
    if delta * 100 >= whole_plays {
        broken.push(format!(
            "after a write to one play the Play delta answer was {delta} bytes, not under 1% of the whole Play answer's {whole_plays}"
        ));
    }
    if whole_events * 20 >= whole {
        broken.push(format!(
            "an ask for the EventNode type alone was answered with {whole_events} of the whole answer's {whole} bytes: other types' records came with it"
        ));
    }
    level!("after a write to one play");

    // Several commits since the last feed, to two plays one of which is written twice.
    world.price(77, 8)?;
    world.price(150, LONG)?;
    world.price(77, LONG)?;
    feed_all!(delta_play, whole_play, delta_all, whole_all, lagging);
    level!("after three writes to two plays");

    // 3. A write that touches no play.
    let at = world.debate()?;
    let probe = world.ask(&rows_ask_of(Some(&play), Some(at)).map_err(st)?)?;
    let fed = feed_all!(delta_play, whole_play, delta_all, whole_all, lagging);
    println!(
        "index-delta-rows: a write of the world alone at {at}: the Play delta answer is {} bytes, a Play ask since {at} \
         holding nothing {}, and its rows reached {:?}",
        fed[0].answer_bytes,
        probe.len(),
        fed[0].reached
    );
    if fed[0].answer_bytes != probe.len() {
        broken.push(format!(
            "after a write that touched no play the Play delta answer was {} bytes, not the {} of one with no record",
            fed[0].answer_bytes,
            probe.len()
        ));
    }
    if fed[0].reached != Some(at) {
        broken.push(format!("the Play delta answer after a write at {at} reached {:?}", fed[0].reached));
    }
    if !fed[0].refused.is_empty() {
        broken.push(format!("the index refused a write that touched no play: {:?}", fed[0].refused));
    }
    if delta_play.fed_at != Some(at) {
        broken.push(format!("the Play feed remembered {:?} after a write at {at}", delta_play.fed_at));
    }
    let again = delta_play.fed(&mut world, None)?;
    if !again.refused.is_empty() || again.reached != Some(at) {
        broken.push(format!(
            "the Play delta since the write that touched no play, at {at}, was refused ({:?}) or reached {:?}",
            again.refused, again.reached
        ));
    }
    let app_wide = delta_all.fed(&mut world, None)?;
    if !app_wide.refused.is_empty() || app_wide.reached != Some(at) {
        broken.push(format!(
            "the app-wide delta since a write at {at} was refused ({:?}) or reached {:?}",
            app_wide.refused, app_wide.reached
        ));
    }
    level!("after a write that touched no play");

    // A move that writes a record that is no play, then a play.
    world.part("add_event", "e-new".to_string())?;
    world.price(3, LONG)?;
    feed_all!(delta_play, whole_play, delta_all, whole_all, lagging);
    level!("after an event and a play");

    // 4. An index that does not reflect the actor where a delta starts.
    let missed = world.price(20, LONG)?;
    feed_all!(delta_play, whole_play, delta_all, whole_all);
    // The lagging index's node asked, and the answer got no further than the node: its rows reached `missed`, the index
    // never took them.
    let lost = world.ask(&lagging.ask()?)?;
    lagging.fed_at = rows_reached(&lost);
    if lagging.fed_at != Some(missed) {
        return Err(Stopped(format!("the lagging index's ask reached {:?}, not {missed}", lagging.fed_at)));
    }
    world.price(21, LONG)?;
    feed_all!(delta_play, whole_play, delta_all, whole_all);
    let (before, now) = (lagging.listed(&play)?, whole_play.listed(&play)?);
    let refusal = lagging.fed(&mut world, None)?;
    println!(
        "index-delta-rows: an index that reflects the world behind {missed} was sent rows since {missed}: refused {:?}",
        refusal.refused
    );
    if refusal.refused != [WORLD_ACTOR.to_string()] {
        broken.push(format!(
            "an index that reflects the world behind {missed} was sent rows since {missed} and refused {:?}, not the world",
            refusal.refused
        ));
    }
    if lagging.fed_at.is_some() {
        broken.push("the feed went on asking since a position its index had refused".to_string());
    }
    if lagging.listed(&play)? != before {
        broken.push("an index took rows since a position it did not reflect the actor at".to_string());
    }
    if differ(&before, &now, &[]).is_none() {
        return Err(Stopped("the lagging index was level with the whole one before it was refused".to_string()));
    }
    let whole_again = lagging.fed(&mut world, None)?;
    if !whole_again.refused.is_empty() {
        broken.push(format!("the whole rows after a refusal were refused: {:?}", whole_again.refused));
    }
    if let Some(why) = differ(&lagging.listed(&play)?, &whole_play.listed(&play)?, &[]) {
        broken.push(format!("the whole rows after a refusal left the index otherwise than the whole-fed one: {why}"));
    }
    world.price(22, LONG)?;
    feed_all!(delta_play, whole_play, delta_all, whole_all);
    let delta_after = lagging.fed(&mut world, None)?;
    if !delta_after.refused.is_empty() {
        broken.push(format!("a delta after the whole rows was refused: {:?}", delta_after.refused));
    }
    if let Some(why) = differ(&lagging.listed(&play)?, &whole_play.listed(&play)?, &[]) {
        broken.push(format!("a delta after the whole rows left the index otherwise than the whole-fed one: {why}"));
    }
    level!("after a refusal and its whole rows");
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(Stopped(why)) = check(&mut broken) {
        eprintln!("index-delta-rows: could not run: {why}");
        return ExitCode::from(2);
    }
    if broken.is_empty() {
        println!("index-delta-rows: ok");
        return ExitCode::SUCCESS;
    }
    for why in &broken {
        println!("index-delta-rows: {why}");
    }
    ExitCode::from(1)
}
