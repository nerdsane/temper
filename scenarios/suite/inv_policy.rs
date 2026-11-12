//! The policy holds by its text: what each fixture bundle's policy says of a caller's move, written out by hand as a
//! table read off that bundle's own text, and every outcome an observer sees held to it.
//!
//! `inv_door` asks the real door again, so it can't see a door that is itself wrong, nor a kernel that asks the door
//! about something other than the move itself (plants/S-AUTH-04). This file evaluates no policy: no Cedar, no
//! statement, no condition. Each fixture bundle the storm loads has a table here. A row reads `(kind of caller,
//! actions, record type, the state the record is in) -> permit or refuse`, and cites the statement of that bundle's
//! text it comes from, or that no statement names that caller, so the default deny decides (S-POLICY-01). A row is data
//! its author read off the text, not a rule the suite works out. No statement of these bundles has a condition, so each
//! row holds from every state, the record's absence included. None names a group, a role or the owners, so no row turns
//! on a grant.
//!
//! What it holds, after every step:
//! - (a) A write commits only where the table permits it. This is checked on each write of each commit in each node's
//!   log of each app actor, as that node serves it, by the commit's principal's kind, its action and the record type it
//!   wrote. It is also checked on each move the one client heard applied, by its request's.
//! - (b) A move the table permits is never refused by the policy (`PolicyRefused`) or for want of a decision
//!   (`EngineError`). That holds for a client's request, as its client heard it. It holds as well for a move made by a
//!   message, a message's outcome, a timer or a module's answer, whose refusal its own actor's log commits (S-WORK-05).
//! - (c) A refusal names what refused it, in its own bundle. A policy refusal a client heard names no statement, since
//!   no fixture holds a forbid ("a move no statement permits has no statement to name", S-POLICY-01's reading). It says
//!   that the callers the table permits that action to would pass. A guard's refusal, heard or committed, names a
//!   sentence that the bundle's text gives that action's guard (S-POLICY-06).
//!
//! What it doesn't judge, and why:
//! - A commit the kernel made on its own (S-AUTH-04: a bookkeeping commit writes no record of the app, and a conversion
//!   takes its authority from its converter).
//! - An app's control actor, whose requests no statement of the bundle decides.
//! - A tenant's platform log.
//!
//! A commit under a bundle no table here holds breaks it, so an app or a version added to the storm comes with its
//! table. A log whose read fails, whatever failed, is kept and read again on its node at every later look; so is a log
//! on a disk a fault changed where it lay, which no look reads while that disk is so. If a kept log goes from its node
//! at a look that can read that node, its actor waits for a look that reads its log on the node that owns it
//! (`Sees::holding`). A log still unread, or an actor still waiting, at the run's end, after the quiet phase,
//! breaks it (`at_the_end`). A write the client heard answered, of a tabled app, in a form this file doesn't read, or a
//! move answered by what is no move's reply, breaks it too, so a change of form can't pass unjudged.
//!
//! What it covers, each ID on another hand's plant it catches (run/unit-notes/suite-coverage.md): S-AUTH-07, a
//! follow-on acts with the principal its cause's commit stored, never as the platform. Its plant, the plant writer's
//! plants/S-AUTH-07/a-message-is-asked-of-the-door-as-the-platform.patch, asks the door of a message's move as the
//! platform, so a take or an outcome's move the relay permits its sender's person is refused; caught at 50 of seeds
//! 0-63 (run/logs/dstp-policy-inv/).
//! check = "a_storm_holds_every_invariant"
//! invariant = "policy_holds"
//! covers = ["S-AUTH-07"] owner = "dstp-policy"
//! route = "dst"
//!
//! Not yet covered: the-door-is-asked-as-a-person-whoever-calls needs a fixture that permits some kind of caller other
//! than a person a move no person may make (the ticket, which follows once the storm installs it); triage T3's
//! the-door-asked-as-a-person, which it catches, is filed against no invariant.
//!
//! Known gaps:
//! - A row that held from one state only couldn't judge a policy refusal its client heard, since such a refusal doesn't
//!   tell its caller how far the record's log had come (Sesh, decision 99). No row does.
//! - Nothing yet asks a floor of how much a run judged.
//! - A commit that a node's log held only between two looks, gone at the next, is never read: the looks come after
//!   every transition, so only a transition that both wrote it and dropped the log could do that.
//! - A version a deploy serves is judged only once its table is here. No storm deploys a second version yet, since
//!   production refuses one over a deployed bundle until evolution lands.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use super::apps::{self, Loaded};
use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

use temper_ir::kinds::App;
use temper_ir::kinds::policy::Who;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Name;
use temper_kernel::asks::Asks;
use temper_kernel::commit::{CommitCause, CommitRecord, MoveReply, RefusedFor};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::outcome::{CallEnded, heard_refusal};
use temper_kernel::refusal::{LetThrough, RefusedBy, WouldLetThrough};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Event;

/// The SPEC IDs this invariant covers, each on a plant it catches (the covers block above).
pub const fn covers() -> &'static [SpecId] {
    &["S-AUTH-07"]
}

/// What a bundle's policy says of a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    Permit,
    Refuse,
}

/// The states of its record a row holds from. A row that held from one state only would be another variant here, and
/// would need that state: a commit's log gives it, and a policy refusal its client heard doesn't (decision 99).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FromState {
    /// Every state, the record's absence included: the statement the row comes from has no condition, and the default
    /// deny has none.
    Any,
}

/// One row of a bundle's table: what its policy says of moves of these actions of this record type, by this kind of
/// caller, from these states, and what in the bundle's text it is read off.
#[derive(Debug)]
struct Row {
    who: CallerKind,
    actions: &'static [&'static str],
    record: &'static str,
    from: FromState,
    says: Says,
    because: &'static str,
}

/// One fixture bundle: how the storm loads it, its table, and each of its guards' sentences by action, as its text
/// gives them.
struct Table {
    name: &'static str,
    /// How the storm loads it.
    loaded: fn() -> Result<Loaded, String>,
    rows: &'static [Row],
    guards: &'static [(&'static str, &'static str)],
}

/// Why the default deny decides a kind of caller no statement names.
const NO_AGENT: &str = "no statement names an agent acting for a person (S-POLICY-01's default deny)";
const NO_APP: &str = "no statement names an app (S-POLICY-01's default deny)";
const NO_PLATFORM: &str =
    "no statement permits the platform a move of the app's records (S-POLICY-01's default deny, S-AUTH-04)";
const NO_ONE: &str = "no statement names an anonymous caller (S-POLICY-01's default deny)";

/// The counter's moves.
const COUNTER_MOVES: &[&str] = &["start", "bump", "stop"];
/// The counter's one statement, in `checks/admission-binary/app.qnt`'s module `counter`.
const COUNTER_STATEMENT: &str =
    "counter's one statement: Permit CallerPerson MovesOf Counter [start, bump, stop] when Always";

/// The counter (`checks/admission-binary/app.qnt`).
const COUNTER: Table = Table {
    name: "counter",
    loaded: apps::counter,
    rows: &[
        Row {
            who: CallerKind::Person,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: COUNTER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// The guarded counter's moves a person's kind decides alone: its stop takes the role `stopper`, which is a grant.
const GUARDED_MOVES: &[&str] = &["start", "bump"];
/// The guarded counter's first statement, in `scenarios/suite/apps/guarded.qnt`'s module `guarded`.
const GUARDED_STATEMENT: &str =
    "guarded's first statement: Permit CallerPerson MovesOf Counter [start, bump] when Always";

/// The guarded counter (`scenarios/suite/apps/guarded.qnt`), which only a written schedule loads. It has no row for a
/// stop, whoever asks: its policy permits one only to a holder of the role `stopper`, which a grant on the app's control
/// actor's log gives, and a row here says what holds from a record's states alone. So a stop asked of it is no row's,
/// and fails closed; the schedule that loads it asks none.
const GUARDED: Table = Table {
    name: "guarded",
    loaded: apps::guarded,
    rows: &[
        Row {
            who: CallerKind::Person,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// The relay's desk's moves, and its runner's.
const DESK_MOVES: &[&str] = &["open_desk", "take"];
const RUNNER_MOVES: &[&str] = &["send_run", "run_landed", "run_turned"];
/// The relay's two statements of moves, in `scenarios/suite/apps/relay.qnt`'s module `relay` (its other two are of
/// reads, which no move is).
const RELAY_DESK: &str = "relay's first statement: Permit CallerPerson MovesOf Desk [open_desk, take] when Always";
const RELAY_RUNNER: &str =
    "relay's second statement: Permit CallerPerson MovesOf Runner [send_run, run_landed, run_turned] when Always";

/// The relay (`scenarios/suite/apps/relay.qnt`).
const RELAY: Table = Table {
    name: "relay",
    loaded: apps::relay,
    rows: &[
        Row {
            who: CallerKind::Person,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Permit,
            because: RELAY_DESK,
        },
        Row {
            who: CallerKind::AgentForPerson,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Permit,
            because: RELAY_RUNNER,
        },
        Row {
            who: CallerKind::AgentForPerson,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    guards: &[
        ("take", "A desk takes what is sent by a message."),
        ("run_landed", "A runner lands by how its message ended."),
        ("run_turned", "A runner turns back by how its message ended."),
    ],
};

/// Every fixture bundle's table.
const TABLES: [&Table; 3] = [&COUNTER, &RELAY, &GUARDED];

/// A table, with the bundle the storm loads it as.
struct Bundle {
    /// Its table, by its place in [`TABLES`]: the look after the quiet phase holds no reference (checks/dst-guards).
    table: usize,
    hash: String,
    app: App,
}

impl Table {
    /// The rows of this table for this kind of caller's move of this action of this record type: what it says, and why.
    /// `Err` where no row names it, or two that do disagree, so the table is not complete.
    fn says(&self, who: CallerKind, record: &str, action: &str) -> Result<&Row, String> {
        let named = |row: &&Row| row.who == who && row.record == record && row.actions.contains(&action);
        let rows: Vec<&Row> = self.rows.iter().filter(named).collect();
        let Some(first) = rows.first() else {
            return Err(format!(
                "the {} table holds no row for {who:?}'s {action} of a {record}, so it is not complete",
                self.name
            ));
        };
        if rows.iter().any(|row| row.says != first.says) {
            return Err(format!(
                "the {} table's rows for {who:?}'s {action} of a {record} disagree: {rows:?}",
                self.name
            ));
        }
        Ok(first)
    }

    /// The callers this table permits this action to from every state, as a policy refusal says who would pass.
    fn would_pass(&self, record: &str, action: &str) -> Vec<LetThrough> {
        let permits = self.rows.iter().filter(|row| {
            row.says == Says::Permit
                && row.record == record
                && row.actions.contains(&action)
                && row.from == FromState::Any
        });
        let each = permits.map(|row| LetThrough {
            who: Who::Caller(row.who),
            on_condition: false,
        });
        each.collect()
    }

    /// Whether this sentence is one the bundle's text gives this action's guard.
    fn guards_with(&self, action: &str, sentence: &str) -> bool {
        self.guards.iter().any(|(of, said)| *of == action && *said == sentence)
    }
}

/// What the invariant keeps between looks.
#[derive(Default)]
struct Kept {
    /// Each fixture as the storm loads it, made at the first look.
    bundles: Option<Vec<Bundle>>,
    /// What each node's log of each actor has been judged at, by position: a position a node filled again with another
    /// commit is judged again.
    judged: BTreeMap<(u64, String), BTreeMap<u64, CommitRecord>>,
    /// Each node's log of an actor whose read failed, or which lay on a disk a fault changed, with why: read again on
    /// that node at every later look until it reads.
    unread: BTreeMap<(u64, String), String>,
    /// Each actor whose log went from a node while that node's log of it was unread, with why: a later look that reads
    /// its log on the node that owns it then judges what that node serves of it, and so the actor.
    waiting: BTreeMap<String, String>,
    /// How many of the client's finished asks have been judged.
    looked: usize,
}

/// The suite's invariant (run/unit-notes/new-dst-design.md): every outcome an observer sees is what the bundle's text
/// says, by its table here.
#[derive(Default)]
pub struct PolicyHolds {
    kept: Mutex<Kept>,
}

impl Invariant for PolicyHolds {
    fn name(&self) -> &'static str {
        "policy_holds"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen).map_err(|what| self.broken(what))
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen).map_err(|what| self.broken(what))?;
        let kept = self
            .kept
            .lock()
            .map_err(|_| self.broken("a check before this one panicked".to_owned()))?;
        if let Some(((node, actor), why)) = kept.unread.iter().next() {
            return Err(self.broken(format!(
                "{actor} on node {node}: its log never read again before the run's end, so what it holds was never \
                 held to its bundle's table: {why} ({} log(s) unread in all)",
                kept.unread.len()
            )));
        }
        match kept.waiting.iter().next() {
            Some((actor, why)) => Err(self.broken(format!(
                "{actor}: the node that owns it never served its log before the run's end, so what it holds was never \
                 held to its bundle's table: {why} ({} actor(s) waiting in all)",
                kept.waiting.len()
            ))),
            None => Ok(()),
        }
    }
}

impl PolicyHolds {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each log each node holds, and each one no look could read before, read now and judged where it reads;
    /// then each ask the client finished since the last look.
    fn look(&self, seen: &dyn Sees) -> Result<(), String> {
        let mut kept = self
            .kept
            .lock()
            .map_err(|_| "a check before this one panicked".to_owned())?;
        if kept.bundles.is_none() {
            kept.bundles = Some(bundles()?);
        }
        let Kept {
            bundles,
            judged,
            unread,
            waiting,
            looked,
        } = &mut *kept;
        let bundles = bundles.as_deref().unwrap_or_default();
        let mut to_read: BTreeSet<(u64, String)> = unread.keys().cloned().collect();
        // Each actor each node owns now, by what its status reports.
        let mut owns: BTreeSet<(u64, String)> = BTreeSet::new();
        for node in seen.nodes() {
            to_read.extend(seen.held(node).into_iter().map(|actor| (node, actor)));
            owns.extend(seen.holding(node).into_iter().map(|actor| (node, actor)));
        }
        // Each actor whose log the node that owns it served this look.
        let mut read_now: BTreeSet<String> = BTreeSet::new();
        for (node, actor) in to_read {
            if !is_an_app_actor(&actor) {
                unread.remove(&(node, actor));
                continue;
            }
            // A disk a fault changed where it lay shows nothing of what a commit left: its log waits for a look that
            // reads it, as a failed read's does.
            if seen.disk_damaged(node) {
                let why = format!("node {node}'s disk was changed by a fault where it lay, so its rows show nothing");
                unread.insert((node, actor), why);
                continue;
            }
            // A read that fails, whatever failed, is no look at that log: it waits for a look that reads it.
            let log = match seen.served_log(node, &actor) {
                Ok(Some(log)) => log,
                Ok(None) => {
                    if let Some(why) = unread.remove(&(node, actor.clone())) {
                        let gone = format!("its log on node {node} went from there before a look read it ({why})");
                        waiting.entry(actor).or_insert(gone);
                    }
                    continue;
                }
                Err(why) => {
                    unread.insert((node, actor), why);
                    continue;
                }
            };
            unread.remove(&(node, actor.clone()));
            if owns.contains(&(node, actor.clone())) {
                read_now.insert(actor.clone());
            }
            let at = judged.entry((node, actor.clone())).or_default();
            for (_, commit) in log {
                if at.get(&commit.position) == Some(&commit) {
                    continue;
                }
                judge_commit(bundles, (node, &actor), &commit)?;
                at.insert(commit.position, commit);
            }
        }
        waiting.retain(|actor, _| !read_now.contains(actor));
        let heard = seen.heard();
        for one in heard.get(*looked..).unwrap_or_default() {
            judge_heard(seen, bundles, one)?;
        }
        *looked = heard.len();
        Ok(())
    }
}

/// Each fixture the storm loads, as it loads it.
fn bundles() -> Result<Vec<Bundle>, String> {
    let mut made = vec![];
    for (at, table) in TABLES.iter().enumerate() {
        let loaded = (table.loaded)().map_err(|why| format!("the {} fixture did not load: {why}", table.name))?;
        made.push(Bundle {
            table: at,
            hash: loaded.hash,
            app: loaded.app,
        });
    }
    Ok(made)
}

/// The table of this bundle.
fn table_of(bundle: &Bundle) -> Result<&'static Table, String> {
    TABLES
        .get(bundle.table)
        .copied()
        .ok_or_else(|| format!("no table is at place {} of TABLES", bundle.table))
}

/// Whether this runtime name is of an actor of an app's records: not a tenant's platform log, nor an app's control
/// actor.
fn is_an_app_actor(actor: &str) -> bool {
    matches!(mint_running(actor), Ok(RunningScope::Actor(handle)) if handle.scope().actor().as_str() != CONTROL_ACTOR)
}

/// The record type a commit's action moves, as the app declares it. An action is named by its record type and its name,
/// and a commit row names its action alone (S-IR-05, S-COMMIT-03's readings of decision 191 (o)), so this is the one type
/// that declares a move of that name; a name no type declares, or two do, names none here.
fn record_of(app: &App, action: &Name) -> Option<String> {
    let mut declaring = app.actions.iter().filter(|declared| declared.name == *action);
    let first = declaring.next()?;
    declaring.next().is_none().then(|| first.record.as_str().to_owned())
}

/// One commit of a node's log of an app actor, held to its bundle's table.
fn judge_commit(bundles: &[Bundle], (node, actor): (u64, &str), commit: &CommitRecord) -> Result<(), String> {
    // The kernel's own commit decides nothing of the app's policy (S-AUTH-04).
    let CommitCause::Move(cause) = commit.cause else {
        return Ok(());
    };
    let at = || format!("{actor} on node {node} at position {}", commit.position);
    let Some(bundle) = bundles.iter().find(|bundle| bundle.hash == commit.bundle) else {
        return Err(format!(
            "{}: a {cause:?} move ({}) committed under bundle {}, which no table here holds",
            at(),
            commit.action.as_str(),
            commit.bundle
        ));
    };
    let table = table_of(bundle)?;
    let who = commit.principal.kind();
    let action = commit.action.as_str();
    match &commit.refused {
        Some(RefusedFor::PolicyRefused | RefusedFor::EngineError { .. }) => {
            let Some(record) = record_of(&bundle.app, &commit.action) else {
                return Err(format!("{}: {action} is no action of the {} bundle", at(), table.name));
            };
            let row = table.says(who, &record, action)?;
            if row.says == Says::Permit {
                return Err(format!(
                    "{}: a {cause:?} move, {who:?}'s {action} of a {record}, was refused {:?}, where the {} table \
                     permits it ({})",
                    at(),
                    commit.refused,
                    table.name,
                    row.because
                ));
            }
        }
        Some(RefusedFor::Guard { sentence }) => {
            if !table.guards_with(action, sentence.0.as_str()) {
                return Err(format!(
                    "{}: a {cause:?} move, {action}, was refused by a guard saying {:?}, which the {} bundle's text \
                     gives no guard of {action}",
                    at(),
                    sentence.0.as_str(),
                    table.name
                ));
            }
        }
        Some(_) => {}
        // A move that wrote nothing still committed as its caller: the table must permit it. A commit of no action the
        // bundle declares, under a move's cause, is the kernel's only where it carries a claim's fact, and moves no
        // record of the app; anything else of no declared action breaks it.
        None if commit.written.is_empty() => {
            let Some(record) = record_of(&bundle.app, &commit.action) else {
                if commit.claims.is_empty() {
                    return Err(format!(
                        "{}: a {cause:?} move of {action}, no action of the {} bundle, committed with no claim's \
                         fact",
                        at(),
                        table.name
                    ));
                }
                return Ok(());
            };
            let row = table.says(who, &record, action)?;
            if row.says == Says::Refuse {
                return Err(format!(
                    "{}: a {cause:?} move, {who:?}'s {action} of a {record}, committed writing nothing, where the {} \
                     table refuses it ({})",
                    at(),
                    table.name,
                    row.because
                ));
            }
        }
        None => {
            for written in &commit.written {
                let record = written.record.as_str();
                let row = table.says(who, record, action)?;
                if row.says == Says::Refuse {
                    return Err(format!(
                        "{}: a {cause:?} move, {who:?}'s {action}, wrote {record} {}, where the {} table refuses it \
                         ({})",
                        at(),
                        written.id.as_str(),
                        table.name,
                        row.because
                    ));
                }
            }
        }
    }
    Ok(())
}

/// One ask the client finished, held to its bundle's table by what its client heard: an applied move the table
/// refuses, a policy refusal of one it permits, and what a refusal names.
fn judge_heard(seen: &dyn Sees, bundles: &[Bundle], heard: &Heard) -> Result<(), String> {
    let Some(Event::Answered { node, reply, .. }) = &heard.ended else {
        return Ok(());
    };
    // A control actor's request and a platform log's are no move of an app's records, which a table names.
    if !is_an_app_actor(&heard.actor) {
        return Ok(());
    }
    let at = || format!("{} answered by node {node}", heard.actor);
    // At a place the storm serves no app, no bundle's policy decides; anything that committed there is judged by its
    // log, by the bundle its commit names.
    let Some(served) = seen.app_served(&heard.actor) else {
        return Ok(());
    };
    let Some(bundle) = bundles.iter().find(|bundle| bundle.app == *served) else {
        return Err(format!(
            "{}: the client asked a move of an app no table here holds",
            at()
        ));
    };
    let table = table_of(bundle)?;
    // A read changes nothing and names no move. A move asked of its record's set, as a node's shell asks one, is read
    // as the move it asks (`Heard::the_move`). A write in a form this file doesn't read (a move with its claims, one
    // under an If-Match or pinned to a bundle), or a move whose answer is no move's reply, would pass unjudged, so it
    // breaks it: a change of form can't slip past the table unseen.
    let Some(request) = heard.the_move() else {
        if Asks::of(&heard.body) == Asks::Nothing {
            return Ok(());
        }
        return Err(format!(
            "{}: the client's write of a {} app is in a form this invariant does not read, so it would pass unjudged",
            at(),
            table.name
        ));
    };
    let Ok((answer, _)) = MoveReply::reflecting(reply) else {
        return Err(format!(
            "{}: the answer to a move of the {} app is no move's reply, so it would pass unjudged",
            at(),
            table.name
        ));
    };
    let who = request.principal.kind();
    let action = request.action.as_str();
    // A move of no action the app declares is refused before any policy (UndeclaredAction), and names none. A request
    // names its action by its set and its name (S-IR-05).
    let Some(record) = bundle
        .app
        .action(&request.set, &request.action)
        .map(|declared| declared.record.as_str().to_owned())
    else {
        return Ok(());
    };
    let row = table.says(who, &record, action)?;
    let told = heard_refusal(CallEnded::Replied(reply));
    match &answer {
        MoveReply::Applied { .. } | MoveReply::Replayed { .. } if row.says == Says::Refuse => Err(format!(
            "{}: {who:?}'s {action} of a {record} was heard {answer:?}, where the {} table refuses it ({})",
            at(),
            table.name,
            row.because
        )),
        MoveReply::Applied { .. } | MoveReply::Replayed { .. } => Ok(()),
        MoveReply::Refused {
            reason: reason @ (RefusedFor::PolicyRefused | RefusedFor::EngineError { .. }),
        } if row.says == Says::Permit => Err(format!(
            "{}: {who:?}'s {action} of a {record} was refused {reason:?}, where the {} table permits it ({})",
            at(),
            table.name,
            row.because
        )),
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => {
            let Some(told) = told else {
                return Err(format!(
                    "{}: {who:?}'s {action} was refused by the policy, naming nothing",
                    at()
                ));
            };
            if told.refused_by != RefusedBy::NoStatement {
                return Err(format!(
                    "{}: {who:?}'s {action} was refused by the policy naming {:?}, where the {} bundle holds no \
                     forbid, so no statement refuses it",
                    at(),
                    told.refused_by,
                    table.name
                ));
            }
            let would = table.would_pass(&record, action);
            // Who would pass is said of each kind once, in no order the promise names.
            let says_so = if let WouldLetThrough::Callers { who } = &told.would_pass {
                who.len() == would.len() && would.iter().all(|one| who.contains(one))
            } else {
                would.is_empty() && told.would_pass == WouldLetThrough::Nothing
            };
            if !says_so {
                return Err(format!(
                    "{}: {who:?}'s {action} was refused by the policy saying {:?} would pass, where the {} table \
                     permits {action} to {would:?}",
                    at(),
                    told.would_pass,
                    table.name
                ));
            }
            Ok(())
        }
        MoveReply::Refused {
            reason: RefusedFor::Guard { sentence },
        } => {
            let named = matches!(&told, Some(told) if matches!(&told.refused_by,
                RefusedBy::Guard { action: of, sentence: said, .. } if of == &request.action && said == sentence));
            if !table.guards_with(action, sentence.0.as_str()) || !named {
                return Err(format!(
                    "{}: {who:?}'s {action} was refused by a guard saying {:?}, told as {told:?}, where the {} \
                     bundle's text gives {action}'s guards {:?}",
                    at(),
                    sentence.0.as_str(),
                    table.name,
                    table.guards
                ));
            }
            Ok(())
        }
        MoveReply::Refused { .. } => Ok(()),
        // Stopped before its key was looked up: nothing of its move ran and nothing was decided, by the policy or
        // anything else (DST findings 185), so it is no outcome a table names; what committed is its log's to judge.
        MoveReply::BeforeItsKey { .. } => Ok(()),
    }
}
