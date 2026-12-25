//! The policy holds by its text: what each fixture bundle's policy says of a caller's move, written out by hand as a
//! table read off that bundle's own text, and every outcome an observer sees held to it.
//!
//! `inv_authz` asks the one authorizer again, so it can't see an authorizer that is itself wrong, nor a kernel that asks the authorizer
//! about something other than the move itself (plants/S-AUTH-04). This file evaluates no policy: no Cedar, no
//! statement, no condition. Each fixture bundle the storm loads has a table here. A row reads `(kind of caller, the
//! roles it holds or the agent's kind, actions, record type, the state the record is in) -> permit or refuse`, and
//! cites the statement of that bundle's text it comes from, or that no statement names that caller, so the default
//! deny decides (S-POLICY-01). A row is data its author read off the text, not a rule the suite works out. The
//! counter's and the relay's rows hold whatever the caller's roles and from every state, since no statement of theirs
//! has a condition or names a role. The ledger's turn on both: post on the clerk role a grant gives, amend on the entry
//! being a draft.
//!
//! What a row turns on is read from what an observer sees:
//! - The caller's roles, from what the client saw, never from a log: at most every role a grant the client asked for
//!   gave the caller, and at least none, since a node decides under the grants it has adopted, which S-POLICY-04 lets
//!   lag, and a take may have come between. A write breaks it only if the table refuses it under every one, and a
//!   refusal only if the table permits it under every one. So a write by a caller no grant the client asked for gave
//!   the role breaks it, and a refusal of a move only a role permits is never judged here: whether a grant reached the
//!   node in time is S-POLICY-04's, which inv_grants holds for the moves its client heard. An agent acting for a
//!   person holds that person's grants and none by its own id (S-AUTH-08, S-POLICY-03, decision 134), so its roles are
//!   read from the grants the client asked for naming that person.
//! - An agent's kind, from the principal its commit stores or its request carries: the kernel sets it from a verified
//!   claim only while the issuer's binding lists that kind, and no agent has one otherwise (S-AUTH-08). Unlike a role,
//!   it is exact: a principal carries one kind or none. A row naming a kind holds as `Who::AgentOfKind` does, closed:
//!   its permit only for an agent known to be of that kind, its refusal for every other agent, one with no kind
//!   included. Whether the kernel read the claim against the binding's list as it was then is not this file's to
//!   judge: scenarios/issuers' agent_kinds_follow_the_binding holds that, by what the agent is told.
//! - The record's state: a commit's, the record as the log's commits before it left it. A refusal a client heard
//!   doesn't say how far the log had come (Sesh, decision 99), so its record may have stood in any state from the log
//!   as the last look before its ask saw it to the log as served now, and it is judged under each. A repeat it heard
//!   (`Replayed { position }`) says where its write committed, which may come before that look: it is judged under the
//!   state the log's commits before that position left, and no other (S-COMMIT-03). A log a node serves from its
//!   latest checkpoint, its rows before it taken out (S-LOG-10: on main in the commit that writes the checkpoint, under
//!   release A's gate once a stored file holds them, and after a restore), is read as this node's walk of it saw it:
//!   where the rows now overlap the commits that walk judged, each the same, or start just past them, at a checkpoint
//!   at their first, the commits it judged before their first stand before them (`whole_log`, `walk_goes_on`);
//!   anything else is read as served, the records before it standing at nothing, as before this reading, so nothing is
//!   judged under a state it could not have had. How far a log had come is a position, never a count of the rows a
//!   node serves.
//! - A timer's fire runs as the identity its arming stored (S-AUTH-07): a fire whose row names another principal than
//!   the commit that armed it breaks it. Every commit, a fire's too, is held to the table as its own row names it.
//!
//! What it holds, after every step:
//! - (a) A write commits only where the table permits it. This is checked on each write of each commit in each node's
//!   log of each app actor, as that node serves it, by the commit's principal's kind, its action, the record type it
//!   wrote, the roles that principal may have held and the state the record stood in. It is also checked on each move
//!   the one client heard applied, by its request's. It breaks only where the table refuses the write under every
//!   roles and state it may have been decided under.
//! - (b) A move the table permits under every roles and state it may have been decided under is never refused by the
//!   policy (`PolicyRefused`) or for want of a decision (`EngineError`). That holds for a client's request, as its
//!   client heard it. It holds as well for a move made by a message, a message's outcome, a timer or a module's
//!   answer, whose refusal its own actor's log commits (S-WORK-05).
//! - (c) A refusal names what refused it, in its own bundle. A policy refusal a client heard names no statement, since
//!   no fixture holds a forbid ("a move no statement permits has no statement to name", S-POLICY-01's reading). It says
//!   that the callers the table permits that action to would pass. A guard's refusal, heard or committed, names a
//!   sentence that the bundle's text gives that action's guard (S-POLICY-06).
//!
//! What it doesn't judge, and why:
//! - A commit the kernel made on its own (S-AUTH-04: a bookkeeping commit writes no record of the app, and a conversion
//!   takes its authority from its converter).
//! - An app's control actor. Its requests are no move, and the move table doesn't judge them; a change of the app that
//!   a statement decides (`ChangesOfApp`: keyed's write of its own vault key, an owner's change request) isn't judged
//!   here yet. That is the change half's (S-POLICY-09, S-DOOR-10).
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
//! plants/S-AUTH-07/a-message-is-authorized-as-the-platform.patch, asks the authorizer of a message's move as the
//! platform, so a take or an outcome's move the relay permits its sender's person is refused; caught at 50 of seeds
//! 0-63 (run/logs/dstp-policy-inv/). The storm of every invariant's clean seeds 0 to 3 reach few follow-ons, so its
//! plants, and plants/S-AUTH-07/a-delivered-move-is-journaled-as-the-platform.patch, were missed or cut short there in
//! the 70-plants run at d07334995; both are filed against the follow-ons storm, whose follow-ons are its workload, and
//! were caught there by this invariant at f53e94bf, the message plant on seeds 2 and 3, the journaled one on seed 2 (re-filed by v2-dst-claims, 21 November).
//! check = "follow_ons_hold_through_a_storm"
//! invariant = "policy_holds"
//! covers = ["S-AUTH-07"] owner = "dstp-policy"
//! route = "dst"
//!
//! Not yet covered: the-authorizer-is-asked-as-a-person-whoever-calls needs a fixture that permits some kind of caller other
//! than a person a move no person may make (the ticket, which follows once the storm installs it); triage T3's
//! the-authorizer-asked-as-a-person, which it catches, is filed against no invariant.
//!
//! Known gaps:
//! - A refusal a client heard is judged under the states its record stood in from the last look before its ask: a
//!   tail a node lost after that look, unacknowledged, can leave the state it was decided on out of them.
//! - Nothing yet asks a floor of how much a run judged.
//! - The kinds counter's rows, the only ones that turn on an agent's kind, judge nothing yet: the one run that installs
//!   it, agent_kinds_follow_the_binding, commits nothing there and only asks `POST /api/authorize`, an ask about a move
//!   that changes nothing, which no table judges. Its table keeps that run from breaking on an app no table holds; a
//!   row of it is held to the kernel only once a run moves a kinds counter.
//! - A commit that a node's log held only between two reads of that log, gone at the next, is never read: while the run
//!   goes on a look reads, after each transition, each log a commit or a restore of it changed or may have (decision
//!   208: `Seen::shown`, `unread::Changed`), so only a change with neither, or a transition that both wrote a commit
//!   and dropped the log, could do that. At the run's end it reads every log.
//! - A version a deploy serves is judged only once its table is here. No storm deploys a second version yet, since
//!   production refuses one over a deployed bundle until evolution lands.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::apps::{self, Loaded};
use super::invariant::{
    Broken, Heard, Invariant, Observed, Seen, Sees, Snapshot, SpecId, checkpoints_of, walk_goes_on,
};
use super::unread::Changed;

use temper_ir::kinds::App;
use temper_ir::kinds::policy::{Grantable, RoleRef, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::asks::Asks;
use temper_kernel::commit::{CommitCause, CommitRecord, MoveReply, RefusedFor};
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest};
use temper_kernel::outcome::{CallEnded, heard_refusal};
use temper_kernel::refusal::{LetThrough, RefusedBy, WouldLetThrough};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::table_of_stored;
use temper_sim::Event;

/// The SPEC IDs this invariant covers, each on a plant it catches (the covers block above).
pub const fn covers() -> &'static [SpecId] {
    &["S-AUTH-07"]
}

/// What a bundle's policy says of a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Says {
    Permit,
    Refuse,
}

/// The states of its record a row holds from, read off its statement's condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FromState {
    /// Every state, the record's absence included: the statement the row comes from has no condition, and the default
    /// deny has none.
    Any,
    /// No record of its type stands: a statement whose condition reads the record holds nothing of one that isn't
    /// there (`Authorizer::of_nothing`).
    Absent,
    /// The record stands in this status.
    Status(&'static str),
}

/// What beyond its kind of caller a row holds for, read off its statement's `who`: a role, or an agent's kind. A caller
/// holds a role by a grant in force that names it, and an agent acting for a person by that person's (Sesh, decision
/// 134; S-POLICY-03). An agent is of a kind only by its verified principal (S-AUTH-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holding {
    /// Whatever roles the caller holds and whatever its kind: its statement names a kind of caller, or no statement
    /// names it.
    Any,
    Holds(&'static str),
    Lacks(&'static str),
    /// Holds neither of two roles: what the default deny leaves of actions each of two roles' statements permits.
    LacksBoth(&'static str, &'static str),
    /// An agent known to be of this kind (`Who::AgentOfKind`'s permit).
    OfKind(&'static str),
    /// Any caller not known to be an agent of this kind: of another kind, or of none.
    NotOfKind(&'static str),
}

/// One row of a bundle's table: what its policy says of moves of these actions of this record type, by this kind of
/// caller holding these roles, from these states, and what in the bundle's text it is read off.
#[derive(Debug)]
struct Row {
    who: CallerKind,
    holding: Holding,
    actions: &'static [&'static str],
    record: &'static str,
    from: FromState,
    says: Says,
    because: &'static str,
}

/// Who a permit of these actions lets through, as its statement's `who` names it, and whether its `when` must hold too:
/// what a policy refusal of one of them says would pass (S-POLICY-06).
#[derive(Clone, Copy, Debug)]
struct Passes {
    actions: &'static [&'static str],
    by: PassBy,
    on_condition: bool,
}

/// A permit's `who`, by a kind of caller, by a role or by an agent's kind.
#[derive(Clone, Copy, Debug)]
enum PassBy {
    Kind(CallerKind),
    Role(&'static str),
    AgentOfKind(&'static str),
}

/// One fixture bundle: how the storm loads it, its table, who each of its permits lets through, and each of its guards'
/// sentences by action, as its text gives them.
struct Table {
    name: &'static str,
    /// How the storm loads it.
    loaded: fn() -> Result<Loaded, String>,
    rows: &'static [Row],
    passes: &'static [Passes],
    guards: &'static [(&'static str, &'static str)],
}

/// The state a move found its record in, as a log shows it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    Absent,
    Status(String),
}

impl Holding {
    /// Whether a caller holding these roles, an agent of this kind if any, is one this row holds for.
    fn holds_for(self, roles: &BTreeSet<String>, kind: Option<&Name>) -> bool {
        match self {
            Self::Any => true,
            Self::Holds(role) => roles.contains(role),
            Self::Lacks(role) => !roles.contains(role),
            Self::LacksBoth(one, other) => !roles.contains(one) && !roles.contains(other),
            Self::OfKind(named) => kind.is_some_and(|kind| kind.as_str() == named),
            Self::NotOfKind(named) => !kind.is_some_and(|kind| kind.as_str() == named),
        }
    }

    /// Whether this row turns on the caller's roles, which only grants give.
    fn reads_roles(self) -> bool {
        matches!(self, Self::Holds(_) | Self::Lacks(_) | Self::LacksBoth(..))
    }
}

impl FromState {
    /// Whether a record in this state is one this row holds from.
    fn holds_for(self, state: &State) -> bool {
        match (self, state) {
            (Self::Any, _) | (Self::Absent, State::Absent) => true,
            (Self::Status(status), State::Status(stood)) => status == stood,
            (Self::Absent, State::Status(_)) | (Self::Status(_), State::Absent) => false,
        }
    }
}

/// Why the default deny decides a kind of caller no statement names.
const NO_AGENT: &str = "no statement names an agent acting for a person (S-POLICY-01's default deny)";
const NO_APP: &str = "no statement names an app (S-POLICY-01's default deny)";
const NO_PLATFORM: &str =
    "no statement permits the platform a move of the app's records (S-POLICY-01's default deny, S-AUTH-04)";
const NO_ONE: &str = "no statement names an anonymous caller (S-POLICY-01's default deny)";
const NO_HOOK: &str = "no statement permits a route this move (S-POLICY-01's default deny)";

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
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: COUNTER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[Passes {
        actions: COUNTER_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// held-first.qnt's first statement, of the counter's moves (its others are of changes of the app).
const HELD_FIRST_STATEMENT: &str =
    "counter's first statement: Permit CallerPerson MovesOf Counter [start, bump, stop] when Always";

/// The first version of a person's own app (`apps/held-first.qnt`): the counter, whose people may also propose and
/// deploy a version of it, which scenarios/lists/evolved_module.rs moves records of before it evolves.
const HELD_FIRST: Table = Table {
    name: "held-first",
    loaded: apps::held_first,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: HELD_FIRST_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: COUNTER_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[Passes {
        actions: COUNTER_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// The converting counter (`apps::held_converted`, scenarios/converters): held-first's counter with a field and a
/// converter added, its moves, guards and statements of moves as they were and a statement of reads after them, which
/// judges no move, so its table is held-first's.
const HELD_CONVERTED: Table = Table {
    name: "held-converted",
    loaded: apps::held_converted,
    ..HELD_FIRST
};

/// The cards brought in from a V1 app's moves.
const CARRIED_MOVES: &[&str] = &["bring_in", "finish", "late"];
/// The cards' one statement of moves, in `apps/carried.qnt`'s module `carried` (its second is of reads).
const CARRIED_STATEMENT: &str =
    "carried's first statement: Permit CallerPerson MovesOf Card [bring_in, finish, late] when Always";

/// The cards a V1 app's records come in as (`apps/carried.qnt`), which only scenarios/migrate installs.
const CARRIED: Table = Table {
    name: "carried",
    loaded: apps::carried,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: CARRIED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: CARRIED_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: CARRIED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: CARRIED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: CARRIED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: CARRIED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[Passes {
        actions: CARRIED_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[
        ("bring_in", "A card comes in open or done."),
        ("late", "A card goes late only by its timer."),
    ],
};

/// The cards that keep people (scenarios/migrate's `a_v1_apps_people_come_in_by_subject`): the carried cards with who
/// last moved each in V1 (`last_by`) and who finished it (`finished_by`), whose finish only a holder of the role
/// `member` makes, and which only the person a sign names signs. Its loader makes the bundle that scenario installs by the same edit of the cards' text (the suite names
/// none of the scenarios' code, checks/dst-guards): a bundle the edit no longer makes is one no table here holds, which
/// breaks the run rather than passing unjudged.
const PEOPLED_MOVES: &[&str] = &["bring_in", "late", "sign"];
const PEOPLED_FINISH: &[&str] = &["finish"];
const PEOPLED_STATEMENT: &str =
    "peopled's second statement: Permit CallerPerson MovesOf Card [bring_in, late, sign] when Always";
const PEOPLED_FINISH_STATEMENT: &str =
    "peopled's first statement: Permit HasRole(member) MovesOf Card [finish] when Always";
const PEOPLED_FINISH_LACKS: &str =
    "no statement permits finish but to a holder of the member role (S-POLICY-01's default deny)";

fn peopled_cards() -> Result<Loaded, String> {
    peopled_cards_and(&[])
}

/// The cards that keep people, which their people may also propose and deploy versions of (scenarios/migrate's
/// `a_retry_naming_a_person_by_subject_gets_its_first_receipt`), by the same edit as that scenario's.
fn retried_cards() -> Result<Loaded, String> {
    peopled_cards_and(&[RETRIED_CHANGES])
}

/// Those cards' later version, whose import takes no `last_by` and keeps the importer.
fn retried_later_cards() -> Result<Loaded, String> {
    peopled_cards_and(&[
        RETRIED_CHANGES,
        (
            ", entered_at: Time, last_by: User, first_by: Opt[User] }",
            ", entered_at: Time, first_by: Opt[User] }",
        ),
        ("lates: 0, last_by: i.last_by,", "lates: 0, last_by: acting_for(c),"),
    ])
}

/// The statements that let the cards' people propose and deploy a version of them, which the policy holds for no move.
const RETRIED_CHANGES: (&str, &str) = (
    "what: MovesOf({ record: \"Card\", moves: [\"finish\"] }), when: Always },",
    "what: MovesOf({ record: \"Card\", moves: [\"finish\"] }), when: Always },\n    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },\n    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppDeploy), when: Always },",
);

fn peopled_cards_and(more: &[(&str, &str)]) -> Result<Loaded, String> {
    let edits: [(&str, &str); 9] = [
        (
            "  type Msg = NoMsgs",
            "  type Msg = NoMsgs\n  type SignIn = { by: User }",
        ),
        (
            "    { name: \"late\", from: Statuses([Open]) },",
            "    { name: \"late\", from: Statuses([Open]) },\n    { name: \"sign\", from: Statuses([Open, Late]) },",
        ),
        (
            "  pure def late_guard(",
            "  pure def sign_guard(t: Row, i: SignIn, c: Ctx): bool = require(i.by == acting_for(c), \"Only the person it names signs a card.\")\n  pure def sign_apply(t: Row, i: SignIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, last_by: i.by }, follow: [] }\n  pure def late_guard(",
        ),
        (
            "type Row = { status: CardStatus, note: str, lates: int }",
            "type Row = { status: CardStatus, note: str, lates: int, last_by: User, first_by: Opt[User], finished_by: Opt[User] }",
        ),
        (
            "type BringInIn = { into: str, note: str, first_at: Time, last_at: Time, entered_at: Time }",
            "type BringInIn = { into: str, note: str, first_at: Time, last_at: Time, entered_at: Time, last_by: User, first_by: Opt[User] }",
        ),
        (
            "next: { status: if (i.into == \"done\") Done else Open, note: i.note, lates: 0 },",
            "next: { status: if (i.into == \"done\") Done else Open, note: i.note, lates: 0, last_by: i.last_by, first_by: i.first_by, finished_by: None },",
        ),
        (
            "{ next: { ...t, status: Done }, follow: [] }",
            "{ next: { ...t, status: Done, finished_by: Some(acting_for(c)) }, follow: [] }",
        ),
        (
            "what: MovesOf({ record: \"Card\", moves: [\"bring_in\", \"finish\", \"late\"] }),",
            "what: MovesOf({ record: \"Card\", moves: [\"bring_in\", \"late\", \"sign\"] }),",
        ),
        (
            "  pure val statements: List[Statement] = [",
            "  pure val roles: List[str] = [\"member\"]\n  pure val statements: List[Statement] = [\n    { decide: Permit, who: HasRole(\"member\"), what: MovesOf({ record: \"Card\", moves: [\"finish\"] }), when: Always },",
        ),
    ];
    apps::edited(
        ("carried.qnt", include_str!("apps/carried.qnt"), &apps::carried()?),
        |text| {
            let mut edited = text.to_owned();
            for &(from, to) in edits.iter().chain(more) {
                if !edited.contains(from) {
                    return None;
                }
                edited = edited.replacen(from, to, 1);
            }
            Some(edited)
        },
    )
}

/// The retried cards and their later version: the people cards' moves, decided as theirs are.
const RETRIED: Table = Table {
    name: "retried",
    loaded: retried_cards,
    ..PEOPLED
};
const RETRIED_LATER: Table = Table {
    name: "retried-later",
    loaded: retried_later_cards,
    ..PEOPLED
};

const PEOPLED: Table = Table {
    name: "peopled",
    loaded: peopled_cards,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: PEOPLED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: PEOPLED_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: PEOPLED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: PEOPLED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: PEOPLED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: PEOPLED_MOVES,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: PEOPLED_FINISH_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: PEOPLED_FINISH_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: PEOPLED_FINISH_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: PEOPLED_FINISH_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: PEOPLED_FINISH_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: PEOPLED_FINISH_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: PEOPLED_FINISH_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: PEOPLED_FINISH_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Permit,
            because: PEOPLED_FINISH_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("member"),
            actions: PEOPLED_FINISH,
            record: "Card",
            from: FromState::Any,
            says: Says::Refuse,
            because: PEOPLED_FINISH_LACKS,
        },
    ],
    passes: &[
        Passes {
            actions: PEOPLED_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: PEOPLED_FINISH,
            by: PassBy::Role("member"),
            on_condition: false,
        },
    ],
    guards: &[
        ("bring_in", "A card comes in open or done."),
        ("late", "A card goes late only by its timer."),
        ("sign", "Only the person it names signs a card."),
    ],
};

/// The guarded counter's moves a person's kind decides alone: its stop takes the role `stopper`, which is a grant.
const GUARDED_MOVES: &[&str] = &["start", "bump"];
const GUARDED_STOP: &[&str] = &["stop"];
/// The guarded counter's two statements of moves, in `scenarios/suite/apps/guarded.qnt`'s module `guarded` (its third
/// is of reads, which no move is), and what its default deny leaves.
const GUARDED_STATEMENT: &str =
    "guarded's first statement: Permit CallerPerson MovesOf Counter [start, bump] when Always";
const GUARDED_STOP_STATEMENT: &str =
    "guarded's second statement: Permit HasRole(stopper) MovesOf Counter [stop] when Always";
const GUARDED_STOP_LACKS: &str =
    "no statement permits stop but to a holder of the stopper role (S-POLICY-01's default deny)";

/// The guarded counter (`scenarios/suite/apps/guarded.qnt`), which only a written schedule loads: its stop's rows turn
/// on the role `stopper`, which a grant on the app's control actor's log gives, as the ledger's post's turn on its
/// clerk.
const GUARDED: Table = Table {
    name: "guarded",
    loaded: apps::guarded,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
    ],
    passes: &[
        Passes {
            actions: GUARDED_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: &["stop"],
            by: PassBy::Role("stopper"),
            on_condition: false,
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
            holding: Holding::Any,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Permit,
            because: RELAY_DESK,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: DESK_MOVES,
            record: "Desk",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Permit,
            because: RELAY_RUNNER,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: RUNNER_MOVES,
            record: "Runner",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[
        Passes {
            actions: DESK_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: RUNNER_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[
        ("take", "A desk takes what is sent by a message."),
        ("run_landed", "A runner lands by how its message ended."),
        ("run_turned", "A runner turns back by how its message ended."),
    ],
};

/// The pager's page's moves.
const PAGE_MOVES: &[&str] = &["ask", "ask_again", "took", "call_failed", "call_refused"];
/// The pager's one statement of moves, in `scenarios/suite/apps/pager.qnt`'s module `pager` (its other is of reads,
/// which no move is).
const PAGER_STATEMENT: &str = "pager's first statement: Permit CallerPerson MovesOf Page [ask, ask_again, took, call_failed, call_refused] when Always";
/// What the pager's answer moves' guards say: only the module's answer ends a page's call.
const ONLY_THE_ANSWER: &str = "Only the module's answer ends it.";

/// The pager (`scenarios/suite/apps/pager.qnt`).
const PAGER: Table = Table {
    name: "pager",
    loaded: apps::pager,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: PAGE_MOVES,
            record: "Page",
            from: FromState::Any,
            says: Says::Permit,
            because: PAGER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: PAGE_MOVES,
            record: "Page",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: PAGE_MOVES,
            record: "Page",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: PAGE_MOVES,
            record: "Page",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: PAGE_MOVES,
            record: "Page",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[Passes {
        actions: PAGE_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[
        ("took", ONLY_THE_ANSWER),
        ("call_failed", ONLY_THE_ANSWER),
        ("call_refused", ONLY_THE_ANSWER),
    ],
};

/// The pager whose authorizer waits longer (scenarios/migrate/originates.rs' paused run): the pager's statements, its own
/// bundle.
const PAGER_WAITING_LONGER: Table = Table {
    name: "pager waiting longer",
    loaded: apps::pager_waiting_longer,
    ..PAGER
};

/// The keyed app's job's moves.
const JOB_MOVES: &[&str] = &["ask", "took", "call_failed", "call_refused"];
/// The keyed app's one statement of moves, in `scenarios/suite/apps/keyed.qnt`'s module `keyed` (its others are of reads
/// and of a change to the app's own key, which no move is).
const KEYED_STATEMENT: &str =
    "keyed's first statement: Permit CallerPerson MovesOf Job [ask, took, call_failed, call_refused] when Always";

/// The keyed app (`scenarios/suite/apps/keyed.qnt`).
const KEYED: Table = Table {
    name: "keyed",
    loaded: apps::keyed,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: JOB_MOVES,
            record: "Job",
            from: FromState::Any,
            says: Says::Permit,
            because: KEYED_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: JOB_MOVES,
            record: "Job",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: JOB_MOVES,
            record: "Job",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: JOB_MOVES,
            record: "Job",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: JOB_MOVES,
            record: "Job",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[Passes {
        actions: JOB_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[
        ("took", ONLY_THE_ANSWER),
        ("call_failed", ONLY_THE_ANSWER),
        ("call_refused", ONLY_THE_ANSWER),
    ],
};

/// The teller's tell's moves.
const TELL_MOVES: &[&str] = &[
    "tell",
    "tell_again",
    "told",
    "tell_failed",
    "tell_unknown",
    "tell_refused",
];
/// The teller's one statement of moves, in `scenarios/suite/apps/teller.qnt`'s module `teller` (its other is of reads).
const TELLER_STATEMENT: &str = "teller's first statement: Permit CallerPerson MovesOf Tell [tell, tell_again, told, \
                                tell_failed, tell_unknown, tell_refused] when Always";
/// What each of the teller's outcome moves' guards says: only an outside call's answer makes it.
const ONLY_THE_EFFECTS_ANSWER: &str = "Only an outside call's answer ends it.";

/// The teller (`scenarios/suite/apps/teller.qnt`).
const TELLER: Table = Table {
    name: "teller",
    loaded: apps::teller,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: TELL_MOVES,
            record: "Tell",
            from: FromState::Any,
            says: Says::Permit,
            because: TELLER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: TELL_MOVES,
            record: "Tell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: TELL_MOVES,
            record: "Tell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: TELL_MOVES,
            record: "Tell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: TELL_MOVES,
            record: "Tell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[Passes {
        actions: TELL_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[
        ("told", ONLY_THE_EFFECTS_ANSWER),
        ("tell_failed", ONLY_THE_EFFECTS_ANSWER),
        ("tell_unknown", ONLY_THE_EFFECTS_ANSWER),
        ("tell_refused", ONLY_THE_EFFECTS_ANSWER),
    ],
};

/// The ledger's moves.
const OPEN_ENTRY: &[&str] = &["open_entry"];
const AMEND: &[&str] = &["amend"];
const POST: &[&str] = &["post"];
const SETTLE: &[&str] = &["settle"];
const OPEN_AMEND_AND_SETTLE: &[&str] = &["open_entry", "amend", "settle"];
/// The ledger's three statements, in `scenarios/suite/apps/ledger.qnt`'s module `ledger`, and what its default deny
/// leaves.
const LEDGER_OPEN: &str = "ledger's first statement: Permit CallerPerson MovesOf Entry [open_entry] when Always";
const LEDGER_AMEND: &str =
    "ledger's second statement: Permit CallerPerson MovesOf Entry [amend] when WhenHolds(still_draft), a draft";
const LEDGER_AMEND_POSTED: &str =
    "ledger's second statement's condition, still_draft, holds of no posted entry, and no other statement names amend";
const LEDGER_AMEND_SETTLED: &str =
    "ledger's second statement's condition, still_draft, holds of no settled entry, and no other statement names amend";
const LEDGER_AMEND_ABSENT: &str =
    "ledger's second statement's condition reads the entry, which holds nothing of one that isn't there";
const LEDGER_POST: &str = "ledger's third statement: Permit HasRole(clerk) MovesOf Entry [post] when Always";
const LEDGER_SETTLE: &str = "ledger's fourth statement: Permit CallerPerson MovesOf Entry [settle] when Always";
const LEDGER_POST_LACKS: &str =
    "no statement permits post but to a holder of the clerk role (S-POLICY-01's default deny)";

/// The ledger (`scenarios/suite/apps/ledger.qnt`): a move only a holder of a role a grant gives may make, and one the
/// policy permits only from one status, so its rows turn on the caller's grants and on the entry's state.
const LEDGER: Table = Table {
    name: "ledger",
    loaded: apps::ledger,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: SETTLE,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_SETTLE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: OPEN_ENTRY,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_OPEN,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: AMEND,
            record: "Entry",
            from: FromState::Status("Draft"),
            says: Says::Permit,
            because: LEDGER_AMEND,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: AMEND,
            record: "Entry",
            from: FromState::Status("Posted"),
            says: Says::Refuse,
            because: LEDGER_AMEND_POSTED,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: AMEND,
            record: "Entry",
            from: FromState::Status("Settled"),
            says: Says::Refuse,
            because: LEDGER_AMEND_SETTLED,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: AMEND,
            record: "Entry",
            from: FromState::Absent,
            says: Says::Refuse,
            because: LEDGER_AMEND_ABSENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_POST,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: LEDGER_POST_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_POST,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: LEDGER_POST_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_POST,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: LEDGER_POST_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_POST,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: LEDGER_POST_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Permit,
            because: LEDGER_POST,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("clerk"),
            actions: POST,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: LEDGER_POST_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: OPEN_AMEND_AND_SETTLE,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: OPEN_AMEND_AND_SETTLE,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: OPEN_AMEND_AND_SETTLE,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: OPEN_AMEND_AND_SETTLE,
            record: "Entry",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[
        Passes {
            actions: OPEN_ENTRY,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: AMEND,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: true,
        },
        Passes {
            actions: POST,
            by: PassBy::Role("clerk"),
            on_condition: false,
        },
        Passes {
            actions: SETTLE,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[("settle", "An entry settles when its time comes.")],
};

/// The waits' moves: the five a caller asks, and the one its timer on Waiting fires as whoever moved it there.
const WAIT_MOVES: &[&str] = &["open", "poke", "settle", "reopen", "close", "lapse"];
/// The waits' one statement of moves, in `checks/status-timers/waits.qnt`'s module `waits` (its other is of reads).
const WAITS_STATEMENT: &str =
    "waits' first statement: Permit CallerPerson MovesOf Wait [open, poke, settle, reopen, close, lapse] when Always";
/// The moves the waits' inbound routes make (S-DOOR-05), and the waits' statement that lets their routes make them.
const WAIT_HOOK_MOVES: &[&str] = &["open", "poke", "settle"];
const WAITS_HOOK_STATEMENT: &str =
    "waits' third statement: Permit CallerHook MovesOf Wait [open, poke, settle] when Always";
/// The waits' moves no route makes.
const WAIT_UNHOOKED_MOVES: &[&str] = &["reopen", "close", "lapse"];

/// The waits (`scenarios/suite/apps/waits.qnt`, checks/status-timers/waits.qnt's authored text).
const WAITS: Table = Table {
    name: "waits",
    loaded: apps::waits,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: WAITS_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WAIT_HOOK_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: WAITS_HOOK_STATEMENT,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WAIT_UNHOOKED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[
        Passes {
            actions: WAIT_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: WAIT_HOOK_MOVES,
            by: PassBy::Kind(CallerKind::Hook),
            on_condition: false,
        },
    ],
    guards: &[("lapse", "A wait lapses only by its timer.")],
};

/// The webhooks app's one move (`scenarios/suite/apps/webhooks.qnt`): only hooks make it.
const WEBHOOK_MOVES: &[&str] = &["record"];
const WEBHOOKS_HOOK_STATEMENT: &str =
    "webhooks' second statement: Permit CallerHook MovesOf HookEvent [record] when Always";

/// The webhooks app (`scenarios/suite/apps/webhooks.qnt`).
const WEBHOOKS: Table = Table {
    name: "webhooks",
    loaded: apps::webhooks,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: WEBHOOK_MOVES,
            record: "HookEvent",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PERSON_NOTE,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: WEBHOOK_MOVES,
            record: "HookEvent",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: WEBHOOK_MOVES,
            record: "HookEvent",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: WEBHOOK_MOVES,
            record: "HookEvent",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: WEBHOOK_MOVES,
            record: "HookEvent",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WEBHOOK_MOVES,
            record: "HookEvent",
            from: FromState::Any,
            says: Says::Permit,
            because: WEBHOOKS_HOOK_STATEMENT,
        },
    ],
    passes: &[Passes {
        actions: WEBHOOK_MOVES,
        by: PassBy::Kind(CallerKind::Hook),
        on_condition: false,
    }],
    guards: &[],
};

/// The belfry's tower's moves and its bells' (`scenarios/suite/apps/belfry.qnt`); a bell's `ring` is its toll's fire.
const TOWER_MOVES: &[&str] = &["found", "hang"];
const BELL_MOVES: &[&str] = &["arm", "ring"];
/// The belfry's two statements of moves, in its module `belfry` (its others are of reads, which no move is).
const BELFRY_TOWER_STATEMENT: &str =
    "belfry's first statement: Permit CallerPerson MovesOf Tower [found, hang] when Always";
const BELFRY_BELL_STATEMENT: &str =
    "belfry's second statement: Permit CallerPerson MovesOf Bell [arm, ring] when Always";

/// The belfry (`scenarios/suite/apps/belfry.qnt`).
const BELFRY: Table = Table {
    name: "belfry",
    loaded: apps::belfry,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: TOWER_MOVES,
            record: "Tower",
            from: FromState::Any,
            says: Says::Permit,
            because: BELFRY_TOWER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: TOWER_MOVES,
            record: "Tower",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: TOWER_MOVES,
            record: "Tower",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: TOWER_MOVES,
            record: "Tower",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: TOWER_MOVES,
            record: "Tower",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: BELL_MOVES,
            record: "Bell",
            from: FromState::Any,
            says: Says::Permit,
            because: BELFRY_BELL_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: BELL_MOVES,
            record: "Bell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: BELL_MOVES,
            record: "Bell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: BELL_MOVES,
            record: "Bell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: BELL_MOVES,
            record: "Bell",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[
        Passes {
            actions: TOWER_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: BELL_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[("ring", "Only its toll rings a bell.")],
};

/// The pens' moves (`scenarios/suite/apps/pens.qnt`): its wait's, the moves that write a note (its wait's `jot` and
/// `add`, taking a pen's message; a note has no move of its own), and its pen's.
const PEN_WAIT_MOVES: &[&str] = &["open", "jot", "add"];
const PEN_NOTE_MOVES: &[&str] = &["jot", "add"];
const PEN_PEN_MOVES: &[&str] = &["write", "write_more", "pen_landed", "pen_turned"];
/// The pens' two statements of moves, in its module `waits` (its others are of reads, which no move is): the first
/// permits the wait's `jot` and `add`, which write a note.
const PENS_WAIT_STATEMENT: &str =
    "the pens' first statement: Permit CallerPerson MovesOf Wait [open, jot, add] when Always";
const PENS_NOTE_STATEMENT: &str = "the pens' first statement, for its wait's jot and add: Permit CallerPerson MovesOf Wait \
                                   [open, jot, add] when Always";
const PENS_PEN_STATEMENT: &str = "the pens' second statement: Permit CallerPerson MovesOf Pen [write, write_more, \
                                  pen_landed, pen_turned] when Always";

/// The pens (`scenarios/suite/apps/pens.qnt`, scenarios/lists' in_parts.rs).
const PENS: Table = Table {
    name: "pens",
    loaded: apps::pens,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: PEN_WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: PENS_WAIT_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: PEN_WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: PEN_WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: PEN_WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: PEN_WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: PEN_WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: PEN_NOTE_MOVES,
            record: "Note",
            from: FromState::Any,
            says: Says::Permit,
            because: PENS_NOTE_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: PEN_NOTE_MOVES,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: PEN_NOTE_MOVES,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: PEN_NOTE_MOVES,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: PEN_NOTE_MOVES,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: PEN_NOTE_MOVES,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: PEN_PEN_MOVES,
            record: "Pen",
            from: FromState::Any,
            says: Says::Permit,
            because: PENS_PEN_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: PEN_PEN_MOVES,
            record: "Pen",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: PEN_PEN_MOVES,
            record: "Pen",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: PEN_PEN_MOVES,
            record: "Pen",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: PEN_PEN_MOVES,
            record: "Pen",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: PEN_PEN_MOVES,
            record: "Pen",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[
        Passes {
            actions: PEN_WAIT_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: PEN_NOTE_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: PEN_PEN_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[
        ("jot", "A note comes by a pen's message."),
        ("jot", "A note has a part."),
        ("add", "A note comes by a pen's message."),
        ("add", "A note is added to once it is there."),
        ("pen_landed", "A pen lands by how its message ended."),
        ("pen_turned", "A pen turns back by how its message ended."),
    ],
};

/// The notes' moves: the waits', and `write`, which the edit adds to the waits' first statement.
const NOTE_MOVES: &[&str] = &["open", "write", "poke", "settle", "reopen", "close", "lapse"];
const NOTES_STATEMENT: &str = "the notes' first statement: Permit CallerPerson MovesOf Wait [open, write, poke, settle, \
                               reopen, close, lapse] when Always";
/// The notes' moves no route makes.
const NOTE_UNHOOKED_MOVES: &[&str] = &["write", "reopen", "close", "lapse"];

/// The notes (scenarios/lists' a_word_is_found_in_any_text_field): the waits with `NOTES_FIELDS` indexed text fields on
/// its wait, `line0` on, and a first move, `write`, that its person may make. Its loader makes the same bundle that
/// scenario installs, by the same edit of the waits' text (the suite names none of the scenarios' code,
/// checks/dst-guards): a bundle the edit no longer makes is one no table here holds, which breaks the run rather than
/// passing unjudged.
const NOTES_FIELDS: usize = 20;

fn notes_waits() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKS: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const TIMERS: &str = "pure val status_timers";
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const MOVES: &str = r#"moves: ["open", "poke", "settle", "reopen", "close", "lapse"] }"#;
    apps::waits_edited(|text| {
        if ![ROW, ASKS, OPEN, TIMERS, OPENED, POKE, MOVES]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let names: Vec<String> = (0..NOTES_FIELDS).map(|at| format!("line{at}")).collect();
        let joined = |each: &dyn Fn(&String) -> String| names.iter().map(each).collect::<Vec<_>>().join(", ");
        let typed = joined(&|name| format!("{name}: str"));
        let marks = joined(&|name| format!(r#"Indexed("{name}")"#));
        let empty = joined(&|name| format!(r#"{name}: """#));
        let given = joined(&|name| format!("{name}: i.{name}"));
        let write = format!(
            "pure def write_guard(i: WriteIn, c: Ctx): bool = true\n  pure def write_apply(i: WriteIn, c: Ctx): \
             Move[Row, Do, Msg, Ask] = {{\n    next: {{ status: Settled, pokes: 0, lapses: 0, {given} }},\n    follow: \
             [],\n  }}\n  {POKE}"
        );
        Some(
            text.replacen(
                ROW,
                &format!("type Row = {{ status: WaitStatus, pokes: int, lapses: int, {typed} }}"),
                1,
            )
            .replacen(ASKS, &format!("{ASKS}\n  type WriteIn = {{ {typed} }}"), 1)
            .replacen(OPEN, &format!("{OPEN}\n    {{ name: \"write\", from: FirstMove }},"), 1)
            .replacen(
                TIMERS,
                &format!("pure val marks: List[Mark] = [{marks}]\n  {TIMERS}"),
                1,
            )
            .replacen(
                OPENED,
                &format!("next: {{ status: Waiting, pokes: 0, lapses: 0, {empty} }},"),
                1,
            )
            .replacen(POKE, &write, 1)
            .replacen(
                MOVES,
                r#"moves: ["open", "write", "poke", "settle", "reopen", "close", "lapse"] }"#,
                1,
            ),
        )
    })
}

const NOTES: Table = Table {
    name: "notes",
    loaded: notes_waits,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: NOTES_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WAIT_HOOK_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: WAITS_HOOK_STATEMENT,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: NOTE_UNHOOKED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[
        Passes {
            actions: NOTE_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: WAIT_HOOK_MOVES,
            by: PassBy::Kind(CallerKind::Hook),
            on_condition: false,
        },
    ],
    guards: &[("lapse", "A wait lapses only by its timer.")],
};

/// The texts' first statement, the notes' own: the edit adds `write` to the waits' first statement as the notes' does.
const TEXTS_STATEMENT: &str = "the texts' first statement: Permit CallerPerson MovesOf Wait [open, write, poke, settle, \
                               reopen, close, lapse] when Always";

/// The texts (scenarios/lists' a_search_of_every_field_reads_only_text_fields): the waits with `TEXTS_FIELDS` indexed
/// text fields on its wait and its int field `TEXTS_NUMBER` indexed too, and the notes' first move, `write`. Its loader
/// makes the same bundle that scenario installs, by the same edit of the waits' text, as the notes' loader does.
const TEXTS_FIELDS: usize = 3;
/// The texts' indexed field that is no text.
const TEXTS_NUMBER: &str = "pokes";

fn texts_waits() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKS: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const TIMERS: &str = "pure val status_timers";
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const MOVES: &str = r#"moves: ["open", "poke", "settle", "reopen", "close", "lapse"] }"#;
    apps::waits_edited(|text| {
        if ![ROW, ASKS, OPEN, TIMERS, OPENED, POKE, MOVES]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let names: Vec<String> = (0..TEXTS_FIELDS).map(|at| format!("line{at}")).collect();
        let joined = |each: &dyn Fn(&String) -> String| names.iter().map(each).collect::<Vec<_>>().join(", ");
        let typed = joined(&|name| format!("{name}: str"));
        let marks = joined(&|name| format!(r#"Indexed("{name}")"#));
        let empty = joined(&|name| format!(r#"{name}: """#));
        let given = joined(&|name| format!("{name}: i.{name}"));
        let write = format!(
            "pure def write_guard(i: WriteIn, c: Ctx): bool = true\n  pure def write_apply(i: WriteIn, c: Ctx): \
             Move[Row, Do, Msg, Ask] = {{\n    next: {{ status: Settled, pokes: 0, lapses: 0, {given} }},\n    follow: \
             [],\n  }}\n  {POKE}"
        );
        Some(
            text.replacen(
                ROW,
                &format!("type Row = {{ status: WaitStatus, pokes: int, lapses: int, {typed} }}"),
                1,
            )
            .replacen(ASKS, &format!("{ASKS}\n  type WriteIn = {{ {typed} }}"), 1)
            .replacen(OPEN, &format!("{OPEN}\n    {{ name: \"write\", from: FirstMove }},"), 1)
            .replacen(
                TIMERS,
                &format!("pure val marks: List[Mark] = [{marks}, Indexed(\"{TEXTS_NUMBER}\")]\n  {TIMERS}"),
                1,
            )
            .replacen(
                OPENED,
                &format!("next: {{ status: Waiting, pokes: 0, lapses: 0, {empty} }},"),
                1,
            )
            .replacen(POKE, &write, 1)
            .replacen(
                MOVES,
                r#"moves: ["open", "write", "poke", "settle", "reopen", "close", "lapse"] }"#,
                1,
            ),
        )
    })
}

const TEXTS: Table = Table {
    name: "texts",
    loaded: texts_waits,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: TEXTS_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: NOTE_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WAIT_HOOK_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: WAITS_HOOK_STATEMENT,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: NOTE_UNHOOKED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[
        Passes {
            actions: NOTE_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: WAIT_HOOK_MOVES,
            by: PassBy::Kind(CallerKind::Hook),
            on_condition: false,
        },
    ],
    guards: &[("lapse", "A wait lapses only by its timer.")],
};

/// The jots' moves: the waits', and `jot`, which the edit adds to the waits' first statement.
const JOT_MOVES: &[&str] = &["open", "jot", "poke", "settle", "reopen", "close", "lapse"];
const JOTS_STATEMENT: &str = "the jots' first statement: Permit CallerPerson MovesOf Wait [open, jot, poke, settle, \
                              reopen, close, lapse] when Always";
/// The jots' moves no route makes.
const JOT_UNHOOKED_MOVES: &[&str] = &["jot", "reopen", "close", "lapse"];

/// The jots (scenarios/lists' an_index_checkpoints_by_bytes_too and an_actor_s_log_stays_within_its_checkpoints): the
/// waits with an indexed text field `note` on its wait and a move `jot` from Settled to Settled that writes it. Its
/// loader makes the same bundle those scenarios install, by the same edit of the waits' text, as the notes' loader does.
fn jots_waits() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKED: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const TIMERS: &str = "pure val status_timers";
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const MOVES: &str = r#"moves: ["open", "poke", "settle", "reopen", "close", "lapse"] }"#;
    apps::waits_edited(|text| {
        if ![ROW, ASKED, OPEN, TIMERS, OPENED, POKE, MOVES]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let jot = format!(
            "pure def jot_guard(t: Row, i: JotIn, c: Ctx): bool = true\n  pure def jot_apply(t: Row, i: JotIn, c: Ctx): \
             Move[Row, Do, Msg, Ask] = {{ next: {{ ...t, note: i.note }}, follow: [] }}\n  {POKE}"
        );
        Some(
            text.replacen(
                ROW,
                "type Row = { status: WaitStatus, pokes: int, lapses: int, note: str }",
                1,
            )
            .replacen(ASKED, &format!("{ASKED}\n  type JotIn = {{ note: str }}"), 1)
            .replacen(
                OPEN,
                &format!("{OPEN}\n    {{ name: \"jot\", from: Statuses([Settled]) }},"),
                1,
            )
            .replacen(
                TIMERS,
                &format!("pure val marks: List[Mark] = [Indexed(\"note\")]\n  {TIMERS}"),
                1,
            )
            .replacen(
                OPENED,
                r#"next: { status: Waiting, pokes: 0, lapses: 0, note: "" },"#,
                1,
            )
            .replacen(POKE, &jot, 1)
            .replacen(
                MOVES,
                r#"moves: ["open", "jot", "poke", "settle", "reopen", "close", "lapse"] }"#,
                1,
            ),
        )
    })
}

const JOTS: Table = Table {
    name: "jots",
    loaded: jots_waits,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: JOT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: JOTS_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: JOT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: JOT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: JOT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: JOT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WAIT_HOOK_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: WAITS_HOOK_STATEMENT,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: JOT_UNHOOKED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[
        Passes {
            actions: JOT_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: WAIT_HOOK_MOVES,
            by: PassBy::Kind(CallerKind::Hook),
            on_condition: false,
        },
    ],
    guards: &[("lapse", "A wait lapses only by its timer.")],
};

/// The noted waits' moves: the waits', and `note`, a first move only its route makes.
const NOTED_MOVES: &[&str] = &["open", "note", "poke", "settle", "reopen", "close", "lapse"];
/// The moves the noted waits' routes make, and the waits' third statement with `note` added, which lets them.
const NOTED_HOOK_MOVES: &[&str] = &["open", "poke", "settle", "note"];
const NOTED_HOOK_STATEMENT: &str =
    "the noted waits' third statement: Permit CallerHook MovesOf Wait [open, poke, settle, note] when Always";
/// The noted waits' move its person may not make: no statement names `note` for a person.
const NOTED_PERSON_REFUSED: &[&str] = &["note"];
const NO_PERSON_NOTE: &str = "no statement permits a person this move (S-POLICY-01's default deny)";

/// The noted waits (scenarios/hooks' an_absent_optional_part_is_none): the waits with a route, `noted`, whose first
/// move, `note`, takes a required `label` and an optional `tag` from the delivery's body. Its loader makes the same
/// bundle that scenario installs, by the same edit of the waits' text, as the notes' loader does.
fn noted_waits() -> Result<Loaded, String> {
    const ROW: &str = "type Row = { status: WaitStatus, pokes: int, lapses: int }";
    const ASKS: &str = "type Ask = NoAsks";
    const OPEN: &str = r#"{ name: "open", from: FirstMove },"#;
    const OPENED: &str = "next: { status: Waiting, pokes: 0, lapses: 0 },";
    const POKE: &str = "pure def poke_guard";
    const HOOKS: &str = r#"who: CallerHook, what: MovesOf({ record: "Wait", moves: ["open", "poke", "settle"] })"#;
    const INTEGRATIONS: &str = "pure val integrations: List[IntegrationDecl] = [";
    apps::waits_edited(|text| {
        if ![ROW, ASKS, OPEN, OPENED, POKE, HOOKS, INTEGRATIONS]
            .iter()
            .all(|line| text.contains(line))
        {
            return None;
        }
        let note = format!(
            "pure def note_guard(i: NoteIn, c: Ctx): bool = true\n  pure def note_apply(i: NoteIn, c: Ctx): Move[Row, \
             Do, Msg, Ask] = {{\n    next: {{ status: Settled, pokes: 0, lapses: 0, label: i.label, tag: \
             or_else(i.tag, \"untagged\") }},\n    follow: [],\n  }}\n  {POKE}"
        );
        let route = format!(
            "{INTEGRATIONS}\n    Route({{\n      name: \"noted\",\n      path: \"/noted\",\n      middleware: \"token_verify\",\n      \
             params: [{{ name: \"header\", value: \"x-hook-token\" }}],\n      keys: [\"token_key\"],\n      event_id: Some(FromBody(\"/event\")),\n      moves: [{{ when: [], move: \"note\", \
             id: FromBody(\"/id\"), inputs: [{{ field: \"label\", part: FromBody(\"/label\") }}, {{ field: \"tag\", \
             part: FromBody(\"/tag\") }}] }}],\n    }}),"
        );
        Some(
            text.replacen(
                ROW,
                "type Row = { status: WaitStatus, pokes: int, lapses: int, label: str, tag: str }",
                1,
            )
            .replacen(
                ASKS,
                &format!("{ASKS}\n  type NoteIn = {{ label: str, tag: Opt[str] }}"),
                1,
            )
            .replacen(OPEN, &format!("{OPEN}\n    {{ name: \"note\", from: FirstMove }},"), 1)
            .replacen(
                OPENED,
                r#"next: { status: Waiting, pokes: 0, lapses: 0, label: "", tag: "" },"#,
                1,
            )
            .replacen(POKE, &note, 1)
            .replacen(
                HOOKS,
                r#"who: CallerHook, what: MovesOf({ record: "Wait", moves: ["open", "poke", "settle", "note"] })"#,
                1,
            )
            .replacen(INTEGRATIONS, &route, 1),
        )
    })
}

const NOTED: Table = Table {
    name: "noted",
    loaded: noted_waits,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: WAIT_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: WAITS_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: NOTED_PERSON_REFUSED,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PERSON_NOTE,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: NOTED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: NOTED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: NOTED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: NOTED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: NOTED_HOOK_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Permit,
            because: NOTED_HOOK_STATEMENT,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: WAIT_UNHOOKED_MOVES,
            record: "Wait",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[
        Passes {
            actions: WAIT_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: NOTED_HOOK_MOVES,
            by: PassBy::Kind(CallerKind::Hook),
            on_condition: false,
        },
    ],
    guards: &[("lapse", "A wait lapses only by its timer.")],
};

/// The filer's moves: a doc's, and a note's.
const ATTACH: &[&str] = &["attach"];
const KEEP: &[&str] = &["keep"];
/// The filer's two statements of moves, in `scenarios/suite/apps/filer.qnt`'s module `filer` (its second and fourth are
/// of reads, which no move is).
const FILER_ATTACH: &str = "filer's first statement: Permit CallerPerson MovesOf Doc [attach] when Always";
const FILER_KEEP: &str = "filer's third statement: Permit CallerPerson MovesOf Note [keep] when Always";

/// The filer (`scenarios/suite/apps/filer.qnt`): each record's one move is its upload.
const FILER: Table = Table {
    name: "filer",
    loaded: apps::filer,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: ATTACH,
            record: "Doc",
            from: FromState::Any,
            says: Says::Permit,
            because: FILER_ATTACH,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: ATTACH,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: ATTACH,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: ATTACH,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: ATTACH,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Permit,
            because: FILER_KEEP,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[
        Passes {
            actions: ATTACH,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: KEEP,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[],
};

/// The kinds counter (scenarios/issuers' agent_kinds_follow_the_binding): the guarded counter with its agent kinds
/// declared, `finder` and `fixer`, and a statement after its stopper's that permits its start to an agent of the kind
/// `fixer`. Its loader makes the same bundle that scenario installs, by the same edit of the guarded counter's text: a
/// bundle the edit no longer makes is one no table here holds, which breaks the run rather than passing unjudged.
const KINDS_GUARDED: &str = include_str!("apps/guarded.qnt");
const KINDS_ROLES: &str = r#"pure val roles: List[str] = ["stopper"]"#;
const KINDS_STOPPER: &str = r#"{ decide: Permit, who: HasRole("stopper"), what: MovesOf({ record: "Counter", moves: ["stop"] }), when: Always },"#;
const KINDS_DECLARED: &str = r#"
  pure val agent_kinds: List[str] = ["finder", "fixer"]"#;
const KINDS_FIXER_STARTS: &str = r#"
    { decide: Permit, who: CallerAgentOfKind("fixer"), what: MovesOf({ record: "Counter", moves: ["start"] }), when: Always },"#;

fn kinds_counter() -> Result<Loaded, String> {
    apps::edited(("guarded.qnt", KINDS_GUARDED, &apps::guarded()?), |text| {
        (text.contains(KINDS_ROLES) && text.contains(KINDS_STOPPER)).then(|| {
            text.replacen(KINDS_ROLES, &format!("{KINDS_ROLES}{KINDS_DECLARED}"), 1)
                .replacen(KINDS_STOPPER, &format!("{KINDS_STOPPER}{KINDS_FIXER_STARTS}"), 1)
        })
    })
}

/// The kinds counter's start, which its third statement permits an agent by its kind, and its bump, which no statement
/// permits an agent.
const KINDS_BUMP: &[&str] = &["bump"];
const KINDS_START: &[&str] = &["start"];
/// Its third statement of moves, the one the edit adds, and what its default deny leaves an agent of no such kind.
const KINDS_FIXER_STATEMENT: &str =
    "the kinds counter's third statement: Permit CallerAgentOfKind(fixer) MovesOf Counter [start] when Always";
const KINDS_NOT_FIXER: &str = "no statement permits start to an agent but one known to be of the kind fixer \
                               (S-POLICY-01's default deny, S-AUTH-08)";

/// The kinds counter's table: the guarded counter's, but an agent's start, which turns on the agent's kind.
const KINDS: Table = Table {
    name: "kinds",
    loaded: kinds_counter,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::OfKind("fixer"),
            actions: KINDS_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: KINDS_FIXER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::NotOfKind("fixer"),
            actions: KINDS_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: KINDS_NOT_FIXER,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: KINDS_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: GUARDED_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("stopper"),
            actions: GUARDED_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: GUARDED_STOP_LACKS,
        },
    ],
    passes: &[
        Passes {
            actions: GUARDED_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: KINDS_START,
            by: PassBy::AgentOfKind("fixer"),
            on_condition: false,
        },
        Passes {
            actions: &["stop"],
            by: PassBy::Role("stopper"),
            on_condition: false,
        },
    ],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// The kinds counter app_scope's a_pass_acts_only_in_its_app installs, by apps' owned_kinds_counter: it declares the
/// role `owner` and lets it give the app's grants, a change of the app no move reads, so the kinds counter's rows hold.
/// Why it is here: that scenario's red for a pass bound to one app giving grants in it (t-v2-run-pass-grants, focus
/// a Forum post) needs an owner who may give grants, and a bundle with no table breaks policy_holds on its first
/// move; it holds that counter's moves to exactly the kinds counter's rows, and judges no grant change.
const OWNED: Table = Table {
    name: "owned kinds",
    loaded: apps::owned_kinds_counter,
    ..KINDS
};

/// The album scenarios/files/unpermitted.rs installs, by apps' album: the filer with its doc's reads a member's, whose
/// moves are the filer's, so the filer's rows hold.
const ALBUM: Table = Table {
    name: "album",
    loaded: apps::album,
    ..FILER
};

/// The large filer scenarios/files/stream.rs installs, by apps' large_filer: the filer with Doc's limit removed and
/// Note's raised to 256 KiB; its moves and policy are the filer's, so the filer's rows hold.
const LARGE_FILER: Table = Table {
    name: "large_filer",
    loaded: apps::large_filer,
    ..FILER
};

/// The filer bringing in's doc moves, and its first statement of moves, in its module `filer` as apps'
/// filer_bringing_in edits it.
const ATTACH_AND_BRING_IN: &[&str] = &["attach", "bring_in"];
const FILER_BRINGING_IN_ATTACH: &str =
    "filer bringing in's first statement: Permit CallerPerson MovesOf Doc [attach, bring_in] when Always";

/// The filer bringing in (scenarios/files/imported.rs, by apps' filer_bringing_in): the filer with an import on its doc,
/// `bring_in`, which takes the doc's file as stored bytes beside the times it carries, any person's as `attach` is
/// (task t-v2-blobs U1).
const FILER_BRINGING_IN: Table = Table {
    name: "filer_bringing_in",
    loaded: apps::filer_bringing_in,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: ATTACH_AND_BRING_IN,
            record: "Doc",
            from: FromState::Any,
            says: Says::Permit,
            because: FILER_BRINGING_IN_ATTACH,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: ATTACH_AND_BRING_IN,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: ATTACH_AND_BRING_IN,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: ATTACH_AND_BRING_IN,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: ATTACH_AND_BRING_IN,
            record: "Doc",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Permit,
            because: FILER_KEEP,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: KEEP,
            record: "Note",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[
        Passes {
            actions: ATTACH_AND_BRING_IN,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: KEEP,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[],
};

/// The shelves' one move: a book is put, and never moved again.
const BOOK_MOVES: &[&str] = &["put"];
/// The shelves' one statement of moves, the same in each of their three versions (their others are of reads, which no
/// move is, and of changes of the app).
const SHELVES_STATEMENT: &str = "the shelves' first statement: Permit CallerPerson MovesOf Book [put] when Always";

/// The shelves' first version (`apps/shelves.qnt`), which a version adds a field to.
const SHELVES: Table = Table {
    name: "shelves",
    loaded: apps::shelves,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: BOOK_MOVES,
            record: "Book",
            from: FromState::Any,
            says: Says::Permit,
            because: SHELVES_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: BOOK_MOVES,
            record: "Book",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: BOOK_MOVES,
            record: "Book",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: BOOK_MOVES,
            record: "Book",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: BOOK_MOVES,
            record: "Book",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Hook,
            holding: Holding::Any,
            actions: BOOK_MOVES,
            record: "Book",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_HOOK,
        },
    ],
    passes: &[Passes {
        actions: BOOK_MOVES,
        by: PassBy::Kind(CallerKind::Person),
        on_condition: false,
    }],
    guards: &[("put", "A book has a title.")],
};

/// The shelves' second version, whose books gain a grade that starts at 7: its moves' policy and guards are the
/// first's.
const SHELVES_GRADED: Table = Table {
    name: "graded shelves",
    loaded: apps::shelves_graded,
    ..SHELVES
};

/// The shelves' third version, whose grade starts at 9: its moves' policy and guards are the first's.
const SHELVES_REGRADED: Table = Table {
    name: "regraded shelves",
    loaded: apps::shelves_regraded,
    ..SHELVES
};

/// The shelves with worth, whose books gain a worth with no initial value: its moves' policy and guards are the first's.
const SHELVES_WORTH: Table = Table {
    name: "shelves with worth",
    loaded: apps::shelves_worth,
    ..SHELVES
};

/// held-first.qnt with a statement that lets its person read its counters (`apps::held_first_read`), which the older
/// life's late-write scenario deploys: its moves' table is held-first's, as a read is no move.
const HELD_FIRST_READ: Table = Table {
    name: "held-first-read",
    loaded: apps::held_first_read,
    ..HELD_FIRST
};

/// The founders' moves, each of which a holder of the role `owner` makes: a paper's, and a Founder's, whose give or
/// take of the role founder goes on by its outcome's path (`scenarios/suite/apps/founders.qnt`).
const FOUNDERS_PAPER: &[&str] = &["write", "tear"];
const FOUNDERS_MOVES: &[&str] = &["add", "given", "remove", "taken", "restore", "turned"];
/// Of a Founder's moves, those a holder of the role `nominator` may make too (scenarios/roles_refused), and those only an
/// owner may; and a Seat's, each an owner's (scenarios/roles_in_order).
const FOUNDERS_NOMINATED: &[&str] = &["add", "given", "turned"];
const FOUNDERS_OWNED: &[&str] = &["remove", "taken", "restore"];
const FOUNDERS_SEAT: &[&str] = &["seat", "unseat", "reseat", "settled", "missed"];
/// The founders' statements of moves, in `founders.qnt`'s module `founders` (its others are of reads, which no move is,
/// and of changes of the app), and what its default deny leaves.
const FOUNDERS_PAPER_STATEMENT: &str =
    "founders' first statement: Permit HasRole(owner) MovesOf Paper [write, tear] when Always";
const FOUNDERS_FOUNDER_STATEMENT: &str = "founders' fourth statement: Permit HasRole(owner) MovesOf Founder [add, given, \
     remove, taken, restore, turned] when Always";
const FOUNDERS_LACKS: &str = "no statement permits a founders' move but to a holder of the owner role (S-POLICY-01's \
     default deny)";
const FOUNDERS_NOMINATOR_STATEMENT: &str =
    "founders' eighth statement: Permit HasRole(nominator) MovesOf Founder [add, given, turned] when Always";
const FOUNDERS_NOMINATED_LACKS: &str = "no statement permits a Founder's add, given or turned but to a holder of the \
     owner or the nominator role (S-POLICY-01's default deny)";
const FOUNDERS_SEAT_STATEMENT: &str = "founders' tenth statement: Permit HasRole(owner) MovesOf Seat [seat, unseat, \
     reseat, settled, missed] when Always";

/// The founders roles_from_records' a_role_follows_its_record installs, by apps' founders: every move of theirs turns on
/// the role `owner`, which the platform's grant gives, as the guarded counter's stop turns on `stopper`, and a Founder's
/// add, given and turned on `nominator` too, which an owner gives (scenarios/roles_refused). The role founder a
/// Founder's or a Seat's follow-on gives lets its holder read papers, and no move, so no row here turns on it. Why it is
/// here: a bundle with no table breaks policy_holds on its first move (t-v2-b6-roles-from-records).
const FOUNDERS: Table = Table {
    name: "founders",
    loaded: apps::founders,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_PAPER_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_PAPER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_PAPER_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_PAPER_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_PAPER_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_PAPER,
            record: "Paper",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_NOMINATOR_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::LacksBoth("owner", "nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_NOMINATED_LACKS,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_NOMINATOR_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::LacksBoth("owner", "nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_NOMINATED_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_NOMINATOR_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::LacksBoth("owner", "nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_NOMINATED_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_NOMINATOR_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::LacksBoth("owner", "nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_NOMINATED_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_NOMINATOR_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::LacksBoth("owner", "nominator"),
            actions: FOUNDERS_NOMINATED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_NOMINATED_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_FOUNDER_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_OWNED,
            record: "Founder",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_SEAT_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_SEAT_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_SEAT_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_SEAT_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Permit,
            because: FOUNDERS_SEAT_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("owner"),
            actions: FOUNDERS_SEAT,
            record: "Seat",
            from: FromState::Any,
            says: Says::Refuse,
            because: FOUNDERS_LACKS,
        },
    ],
    passes: &[
        Passes {
            actions: FOUNDERS_PAPER,
            by: PassBy::Role("owner"),
            on_condition: false,
        },
        Passes {
            actions: FOUNDERS_MOVES,
            by: PassBy::Role("owner"),
            on_condition: false,
        },
        Passes {
            actions: FOUNDERS_NOMINATED,
            by: PassBy::Role("nominator"),
            on_condition: false,
        },
        Passes {
            actions: FOUNDERS_SEAT,
            by: PassBy::Role("owner"),
            on_condition: false,
        },
    ],
    guards: &[
        ("given", "A founder holds the role by how its give ended."),
        ("taken", "A founder is gone by how its take ended."),
        ("turned", "A founder turns by how its grant's change ended."),
        ("settled", "A seat's change settles by how it ended."),
        ("missed", "A seat's change misses by how it ended."),
    ],
};

/// The crew (scenarios/agent_cap's an_agent_moves_only_by_the_roles_it_was_hired_for), by apps' crew: the guarded
/// counter whose start only a person makes, whose bump a holder of `bumper` makes and whose stop a holder of `stopper`,
/// and whose counters a holder of `watcher` reads. Its rows are what its text says to a caller holding its person's
/// roles. An agent hired for fewer is refused more, which its credential says (S-AUTH-08) and no table does, so only
/// that run judges it, by what each agent is told; a move a capped agent commits is one its person's roles permit, so
/// these rows hold of it too.
const CREW_START: &[&str] = &["start"];
const CREW_BUMP: &[&str] = &["bump"];
const CREW_STOP: &[&str] = &["stop"];
const CREW_START_STATEMENT: &str = "crew's first statement: Permit CallerPerson MovesOf Counter [start] when Always";
const CREW_BUMP_STATEMENT: &str = "crew's second statement: Permit HasRole(bumper) MovesOf Counter [bump] when Always";
const CREW_STOP_STATEMENT: &str = "crew's third statement: Permit HasRole(stopper) MovesOf Counter [stop] when Always";
const CREW_BUMP_LACKS: &str =
    "no statement permits bump but to a holder of the bumper role (S-POLICY-01's default deny)";
const CREW_STOP_LACKS: &str =
    "no statement permits stop but to a holder of the stopper role (S-POLICY-01's default deny)";

const CREW: Table = Table {
    name: "crew",
    loaded: apps::crew,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_START_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_BUMP_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_BUMP_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_BUMP_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_BUMP_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_BUMP_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_BUMP_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_BUMP_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_BUMP_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_BUMP_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("bumper"),
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_BUMP_LACKS,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Holds("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Lacks("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_STOP_LACKS,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Holds("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Lacks("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_STOP_LACKS,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Holds("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Lacks("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_STOP_LACKS,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Holds("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Lacks("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_STOP_LACKS,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Holds("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: CREW_STOP_STATEMENT,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Lacks("stopper"),
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: CREW_STOP_LACKS,
        },
    ],
    passes: &[
        Passes {
            actions: CREW_START,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: CREW_BUMP,
            by: PassBy::Role("bumper"),
            on_condition: false,
        },
        Passes {
            actions: CREW_STOP,
            by: PassBy::Role("stopper"),
            on_condition: false,
        },
    ],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// The plain counter (scenarios/agent_cap's an_agent_moves_only_by_the_roles_it_was_hired_for), by apps' plain: the
/// guarded counter with no roles, whose start a person or an agent of the kind `fixer` makes, whose bump a person or
/// any agent acting for one makes, and whose stop no one does. Its rows are what its text says to an uncapped caller:
/// a capped one is refused the bump, which its credential says (S-AUTH-08) and no table does, and that run only asks
/// it, by `POST /api/authorize`, which no table judges.
const PLAIN_START_STATEMENT: &str =
    "plain's first statement: Permit CallerPerson MovesOf Counter [start, bump] when Always";
const PLAIN_FIXER_STATEMENT: &str =
    "plain's second statement: Permit CallerAgentOfKind(fixer) MovesOf Counter [start] when Always";
const PLAIN_AGENT_BUMP_STATEMENT: &str =
    "plain's third statement: Permit CallerAgent MovesOf Counter [bump] when Always";
const PLAIN_NO_STOP: &str = "no statement permits stop (S-POLICY-01's default deny)";

const PLAIN: Table = Table {
    name: "plain",
    loaded: apps::plain,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: PLAIN_START_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::OfKind("fixer"),
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: PLAIN_FIXER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::NotOfKind("fixer"),
            actions: CREW_START,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: KINDS_NOT_FIXER,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: CREW_BUMP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Permit,
            because: PLAIN_AGENT_BUMP_STATEMENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: GUARDED_MOVES,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: PLAIN_NO_STOP,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: PLAIN_NO_STOP,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: PLAIN_NO_STOP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: PLAIN_NO_STOP,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: CREW_STOP,
            record: "Counter",
            from: FromState::Any,
            says: Says::Refuse,
            because: PLAIN_NO_STOP,
        },
    ],
    passes: &[
        Passes {
            actions: GUARDED_MOVES,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: CREW_START,
            by: PassBy::AgentOfKind("fixer"),
            on_condition: false,
        },
    ],
    guards: &[
        ("start", "A count starts at zero or more."),
        ("bump", "A bump adds something."),
    ],
};

/// The standing app's moves (`scenarios/upgrade_standing/standing.qnt`), each of which any person makes: a Giver's,
/// a Caller's and a Clock's, each of whose gives of the role founder goes on by its outcome's path.
const STANDING_GIVER: &[&str] = &["add", "given", "turned"];
const STANDING_CALLER: &[&str] = &[
    "ask",
    "told",
    "tell_failed",
    "tell_unknown",
    "tell_refused",
    "given",
    "turned",
];
const STANDING_CLOCK: &[&str] = &["wind", "fire", "given", "turned"];
/// The standing app's three statements of moves, in `standing.qnt`'s module `standing` (its others are of reads, which
/// no move is, and of a change of the app).
const STANDING_GIVER_STATEMENT: &str =
    "standing's first statement: Permit CallerPerson MovesOf Giver [add, given, turned] when Always";
const STANDING_CALLER_STATEMENT: &str =
    "standing's third statement: Permit CallerPerson MovesOf Caller [ask, told, tell_*, given, turned] when Always";
const STANDING_CLOCK_STATEMENT: &str =
    "standing's fifth statement: Permit CallerPerson MovesOf Clock [wind, fire, given, turned] when Always";

/// The standing app scenarios/upgrade_standing's freezes hold, as `edited` makes it over the guarded counter's record:
/// every move of its is any person's, as the filer's are, so a move a frozen row holds is judged without the grants
/// given before the upgrade, which a run started from the freeze never sent; only its grants turn on the role `owner`.
/// Why it is here: a bundle with no table breaks policy_holds on its first move (t-v2-b6-roles-from-records, the lead's
/// ruling F1).
const STANDING: Table = Table {
    name: "standing",
    loaded: standing,
    rows: &[
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: STANDING_GIVER,
            record: "Giver",
            from: FromState::Any,
            says: Says::Permit,
            because: STANDING_GIVER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: STANDING_GIVER,
            record: "Giver",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: STANDING_GIVER,
            record: "Giver",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: STANDING_GIVER,
            record: "Giver",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: STANDING_GIVER,
            record: "Giver",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: STANDING_CALLER,
            record: "Caller",
            from: FromState::Any,
            says: Says::Permit,
            because: STANDING_CALLER_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: STANDING_CALLER,
            record: "Caller",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: STANDING_CALLER,
            record: "Caller",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: STANDING_CALLER,
            record: "Caller",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: STANDING_CALLER,
            record: "Caller",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
        Row {
            who: CallerKind::Person,
            holding: Holding::Any,
            actions: STANDING_CLOCK,
            record: "Clock",
            from: FromState::Any,
            says: Says::Permit,
            because: STANDING_CLOCK_STATEMENT,
        },
        Row {
            who: CallerKind::AgentForPerson,
            holding: Holding::Any,
            actions: STANDING_CLOCK,
            record: "Clock",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_AGENT,
        },
        Row {
            who: CallerKind::App,
            holding: Holding::Any,
            actions: STANDING_CLOCK,
            record: "Clock",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_APP,
        },
        Row {
            who: CallerKind::Platform,
            holding: Holding::Any,
            actions: STANDING_CLOCK,
            record: "Clock",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_PLATFORM,
        },
        Row {
            who: CallerKind::Anonymous,
            holding: Holding::Any,
            actions: STANDING_CLOCK,
            record: "Clock",
            from: FromState::Any,
            says: Says::Refuse,
            because: NO_ONE,
        },
    ],
    passes: &[
        Passes {
            actions: STANDING_GIVER,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: STANDING_CALLER,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
        Passes {
            actions: STANDING_CLOCK,
            by: PassBy::Kind(CallerKind::Person),
            on_condition: false,
        },
    ],
    guards: &[
        ("given", "A give ends by how it ended."),
        ("turned", "A give ends by how it ended."),
        ("told", "Only the call's end gives."),
        ("tell_failed", "Only the call's end gives."),
        ("tell_unknown", "Only the call's end gives."),
        ("tell_refused", "Only the call's end gives."),
        ("fire", "A clock fires only by its timer."),
    ],
};

/// The standing app (`scenarios/upgrade_standing/standing.qnt`) through the one generator and the one loader, under
/// the guarded counter's record as admission journals it, as `apps::edited` makes one.
fn standing() -> Result<Loaded, String> {
    apps::edited(("standing.qnt", STANDING_APP, &apps::guarded()?), |text| {
        Some(text.to_owned())
    })
}
const STANDING_APP: &str = include_str!("../upgrade_standing/standing.qnt");

/// Every fixture bundle's table.
// Both sides of train 1b added a table (OWNED, JOTS), B1 added PENS, t-v2-blob-bytes ALBUM, hook-optional NOTED,
// t-v2-evolve-never-scans-actors HELD_FIRST_READ, t-v2-index-copies-converted-fields HELD_CONVERTED, and
// t-v2-index-copies-default-at-read the shelves' three, t-v2-subject-inputs PEOPLED, and t-v2-b6-roles-from-records
// FOUNDERS, and its upgrade proof STANDING, and t-v2-credential-caps-agent-moves CREW and PLAIN, and
// t-v2-retry-receipt-across-nodes RETRIED and RETRIED_LATER, and t-v2-list-decides-per-record SHELVES_WORTH, and
// t-v2-blobs FILER_BRINGING_IN, and t-v2-held-app-originates-nothing PAGER_WAITING_LONGER, and
// t-v2-door-middleware WEBHOOKS, and t-v2-blob-upload-streams LARGE_FILER; the count is 37.
const TABLES: [&Table; 37] = [
    &COUNTER,
    &RELAY,
    &PAGER,
    &PAGER_WAITING_LONGER,
    &LEDGER,
    &GUARDED,
    &WAITS,
    &WEBHOOKS,
    &KEYED,
    &TELLER,
    &FILER,
    &CARRIED,
    &PEOPLED,
    &KINDS,
    &NOTES,
    &TEXTS,
    &HELD_FIRST,
    &HELD_FIRST_READ,
    &JOTS,
    &BELFRY,
    &OWNED,
    &PENS,
    &ALBUM,
    &NOTED,
    &HELD_CONVERTED,
    &SHELVES,
    &SHELVES_GRADED,
    &SHELVES_REGRADED,
    &SHELVES_WORTH,
    &FOUNDERS,
    &STANDING,
    &CREW,
    &PLAIN,
    &RETRIED,
    &RETRIED_LATER,
    &FILER_BRINGING_IN,
    &LARGE_FILER,
];

/// A table, with the bundle the storm loads it as.
struct Bundle {
    /// Its table, by its place in [`TABLES`]: the look after the quiet phase holds no reference (checks/dst-guards).
    table: usize,
    hash: String,
    app: App,
}

impl Table {
    /// This table's rows for this kind of caller's move of this action of this record type, whatever its roles and
    /// state.
    fn rows_for(&self, who: CallerKind, record: &str, action: &str) -> Vec<&Row> {
        let named = |row: &&Row| row.who == who && row.record == record && row.actions.contains(&action);
        self.rows.iter().filter(named).collect()
    }

    /// Whether any of those rows turns on the caller's roles, and whether any turns on the record's state. A row that
    /// turns on an agent's kind needs neither: the principal carries it.
    fn turns_on(&self, who: CallerKind, record: &str, action: &str) -> (bool, bool) {
        let rows = self.rows_for(who, record, action);
        (
            rows.iter().any(|row| row.holding.reads_roles()),
            rows.iter().any(|row| row.from != FromState::Any),
        )
    }

    /// What this table says of this move by a caller holding these roles, its record in this state: the row that says
    /// it. `Err` where no row names the case, or two that do disagree, so the table is not complete.
    fn says(
        &self,
        (caller, roles): (&Principal, &BTreeSet<String>),
        (record, action): (&str, &str),
        state: &State,
    ) -> Result<&Row, String> {
        let who = caller.kind();
        let rows = self.rows_for(who, record, action);
        let rows: Vec<&Row> = rows
            .into_iter()
            .filter(|row| row.holding.holds_for(roles, caller.agent_kind()) && row.from.holds_for(state))
            .collect();
        let Some(first) = rows.first() else {
            return Err(format!(
                "the {} table holds no row for {who:?}'s {action} of a {record} holding {roles:?}, of the agent kind \
                 {:?}, from {state:?}, so it is not complete",
                self.name,
                caller.agent_kind()
            ));
        };
        if rows.iter().any(|row| row.says != first.says) {
            return Err(format!(
                "the {} table's rows for {who:?}'s {action} of a {record} holding {roles:?} from {state:?} disagree: \
                 {rows:?}",
                self.name
            ));
        }
        Ok(first)
    }

    /// What it says over each roles the caller may have held and each state its record may have stood in, as the move
    /// was decided: each verdict, with a row that says it.
    fn verdicts(
        &self,
        caller: &Principal,
        (record, action): (&str, &str),
        (roles, states): (&[BTreeSet<String>], &[State]),
    ) -> Result<BTreeMap<Says, &Row>, String> {
        let who = caller.kind();
        let mut said = BTreeMap::new();
        for held in roles {
            for state in states {
                let row = self.says((caller, held), (record, action), state)?;
                said.entry(row.says).or_insert(row);
            }
        }
        if said.is_empty() {
            return Err(format!(
                "{who:?}'s {action} of a {record} has no roles or no state it may have been decided under"
            ));
        }
        Ok(said)
    }

    /// Who the permits of this action let through, as a policy refusal of it says would pass.
    fn would_pass(&self, action: &str) -> Result<Vec<LetThrough>, String> {
        let mut who = vec![];
        for passes in self.passes.iter().filter(|passes| passes.actions.contains(&action)) {
            let by = match passes.by {
                PassBy::Kind(kind) => Who::Caller(kind),
                PassBy::Role(role) => Who::Role(RoleRef(
                    Name::parse(role).map_err(|why| format!("no role {role}: {why:?}"))?,
                )),
                PassBy::AgentOfKind(kind) => {
                    Who::AgentOfKind(Name::parse(kind).map_err(|why| format!("no agent kind {kind}: {why:?}"))?)
                }
            };
            who.push(LetThrough {
                who: by,
                on_condition: passes.on_condition,
            });
        }
        Ok(who)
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
    judged: Judged,
    /// Each node's log of an actor whose read failed, or which lay on a disk a fault changed, with why: read again on
    /// that node at every later look until it reads.
    unread: BTreeMap<(u64, String), String>,
    /// Each actor whose log went from a node while that node's log of it was unread, with why: a later look that reads
    /// its log on the node that owns it then judges what that node serves of it, and so the actor.
    waiting: BTreeMap<String, String>,
    /// How many of the client's finished asks have been looked at.
    looked: usize,
    /// How far each actor's log had come at the last look, the position past its last commit as the furthest a node
    /// served it: what a move asked after that look found, at the least. A position and not a count of rows, since a
    /// log trimmed at a checkpoint serves fewer rows than it has commits.
    lengths: BTreeMap<String, usize>,
    /// For each ask the client sent, by its id, how far its actor's log had come at the last look before any look saw
    /// it: many go on at once, and they finish in the order their ends are heard, not the order sent.
    floors: BTreeMap<u64, usize>,
    /// Each finished ask, by its place among the client's, whose judging needs a log that didn't read: judged at a
    /// later look, and at the run's end it must have been.
    pending: BTreeMap<usize, String>,
    /// For the seed's report (`judged`): how many times a commit, and an answer the client heard, was held to its
    /// bundle's table, each a verdict of the table asked.
    asked: (u64, u64),
}

/// What each node's log of each actor has been judged at, by position.
type Judged = BTreeMap<(u64, String), BTreeMap<u64, CommitRecord>>;

/// Why a look couldn't hold something to its table.
enum Unjudged {
    /// What it needs didn't read now: a later look tries again, and the run's end must have read it.
    NotYet(String),
    /// What an observer sees breaks it.
    Broken(String),
}

impl From<String> for Unjudged {
    fn from(what: String) -> Self {
        Self::Broken(what)
    }
}

/// The suite's invariant (run/unit-notes/new-dst-design.md): every outcome an observer sees is what the bundle's text
/// says, by its table here.
#[derive(Default)]
pub struct PolicyHolds {
    kept: RefCell<Kept>,
    /// Which logs a look reads (decision 208): while the run goes on, each a commit or a restore of the transition
    /// changed, and at the run's end each every node has a place for.
    changed: Changed,
}

impl Invariant for PolicyHolds {
    fn name(&self) -> &'static str {
        "policy_holds"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now).map_err(|what| self.broken(what))
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen).map_err(|what| self.broken(what))?;
        let kept = self
            .kept
            .try_borrow_mut()
            .map_err(|_| self.broken("this check's state is already in use by another look".to_owned()))?;
        if let Some(((node, actor), why)) = kept.unread.iter().next() {
            return Err(self.broken(format!(
                "{actor} on node {node}: its log never read again before the run's end, so what it holds was never \
                 held to its bundle's table: {why} ({} log(s) unread in all)",
                kept.unread.len()
            )));
        }
        if let Some((at, why)) = kept.pending.iter().next() {
            return Err(self.broken(format!(
                "the client's ask {at} was never judged before the run's end, since a log it needs never read: {why} \
                 ({} ask(s) unjudged in all)",
                kept.pending.len()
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
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(kept) = self.kept.try_borrow() else {
            return vec![];
        };
        let (commits, answers) = kept.asked;
        vec![
            ("commits held to their bundle's table", commits),
            ("answers held to it", answers),
        ]
    }
}

impl PolicyHolds {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each log a commit or a restore of this transition changed (`new`, decision 208), or at the run's end
    /// each log each node holds, and each one no look could read before, and each of an actor waiting for its owner to
    /// serve it, on the node that owns it, read now and judged where it reads; then each ask the client finished since
    /// the last look.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), String> {
        let mut kept = self
            .kept
            .try_borrow_mut()
            .map_err(|_| "this check's state is already in use by another look".to_owned())?;
        if kept.bundles.is_none() {
            kept.bundles = Some(bundles()?);
        }
        let Kept {
            bundles,
            judged,
            unread,
            waiting,
            looked,
            lengths,
            floors,
            pending,
            asked: (commits_asked, answers_asked),
        } = &mut *kept;
        let bundles = bundles.as_deref().unwrap_or_default();
        // How far each ask's actor's log had come by the last look before any look saw the ask.
        // Each ask no look has seen finish, finished since or going on: what finished before was seen then.
        let new_or_going = seen
            .heard()
            .get(*looked..)
            .unwrap_or_default()
            .iter()
            .chain(seen.asking());
        for ask in new_or_going {
            floors
                .entry(ask.id)
                .or_insert_with(|| lengths.get(&ask.actor).copied().unwrap_or(0));
        }
        let mut to_read: BTreeSet<(u64, String)> = unread.keys().cloned().collect();
        to_read.extend(self.changed.to_read(new, seen)?);
        // Each actor each node owns now, by what its status reports; one waiting for its owner to serve it is read
        // there.
        let mut owns: BTreeSet<(u64, String)> = BTreeSet::new();
        for node in seen.nodes() {
            owns.extend(seen.holding(node).into_iter().map(|actor| (node, actor)));
        }
        to_read.extend(owns.iter().filter(|(_, actor)| waiting.contains_key(actor)).cloned());
        // Each actor whose log the node that owns it served this look.
        let mut read_now: BTreeSet<String> = BTreeSet::new();
        for (node, actor) in to_read {
            if !is_an_app_actor(&actor) {
                unread.remove(&(node, actor));
                continue;
            }
            // A read that fails, whatever failed, is no look at that log: it waits for a look that reads it.
            let log = match seen.served_log(node, &actor) {
                Ok(Some(log)) => log,
                Ok(None) => {
                    if new.is_some() {
                        self.changed.read(seen, (node, &actor), false)?;
                    }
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
            self.changed.read(seen, (node, &actor), true)?;
            if owns.contains(&(node, actor.clone())) {
                read_now.insert(actor.clone());
            }
            let log: Vec<CommitRecord> = log.into_iter().map(|(_, commit)| commit).collect();
            let longest = lengths.entry(actor.clone()).or_insert(0);
            *longest = (*longest).max(end_of(&log));
            let log = whole_log(seen, judged, (node, &actor), log);
            let at = judged.entry((node, actor.clone())).or_default();
            match judge_log(seen, bundles, (node, &actor), &log, (at, &mut *commits_asked)) {
                Ok(()) => {}
                Err(Unjudged::NotYet(why)) => {
                    unread.insert((node, actor), why);
                }
                Err(Unjudged::Broken(what)) => return Err(what),
            }
        }
        waiting.retain(|actor, _| !read_now.contains(actor));
        let heard = seen.heard();
        let mut asked: Vec<usize> = std::mem::take(pending).into_keys().collect();
        asked.extend(*looked..heard.len());
        for at in asked {
            let (Some(one), Some(&floor)) = (heard.get(at), heard.get(at).and_then(|one| floors.get(&one.id))) else {
                return Err(format!(
                    "the client's ask {at} is not among the {} it has finished",
                    heard.len()
                ));
            };
            match judge_heard(seen, (bundles, judged), one, (floor, &mut *answers_asked)) {
                Ok(()) => {}
                Err(Unjudged::NotYet(why)) => {
                    pending.insert(at, why);
                }
                Err(Unjudged::Broken(what)) => return Err(what),
            }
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

/// A bundle no fixture loads as, as a node serves it: the bytes admission's store holds under its hash, read through the
/// kernel's reader, have the table of the fixture whose app they read as. An app stored at the release before is served
/// so (S-EVOLVE-04), and its moves answer to the same table.
fn stored_bundle(actor: &str, hash: &str, bundles: &[Bundle]) -> Option<Bundle> {
    let Ok(RunningScope::Actor(handle)) = mint_running(actor) else {
        return None;
    };
    let stored = apps::stored_anywhere(&handle.app(), hash)?;
    let app = table_of_stored(&stored).ok()?.app().clone();
    let table = bundles.iter().find(|bundle| bundle.app == app)?.table;
    Some(Bundle {
        table,
        hash: hash.to_owned(),
        app,
    })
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

/// Each record of an actor, by its type and id, with its fields as its log last wrote them.
type Stood = BTreeMap<(Name, OpaqueId), BTreeMap<Name, Value>>;

/// One node's log of an app actor, each commit not judged before held to its bundle's table, in order, each on the
/// records as the commits before it left them. Each commit judged is kept in `judged_at`.
fn judge_log(
    seen: &dyn Sees,
    bundles: &[Bundle],
    (node, actor): (u64, &str),
    log: &[CommitRecord],
    (judged_at, asked): (&mut BTreeMap<u64, CommitRecord>, &mut u64),
) -> Result<(), Unjudged> {
    // The records as the commits before the first one not judged before left them, folded only once one is found,
    // and then kept up past each commit: a look that finds nothing new folds nothing.
    let mut stood: Option<Stood> = None;
    for (at, commit) in log.iter().enumerate() {
        if judged_at.get(&commit.position) != Some(commit) {
            let before = stood.get_or_insert_with(|| fold(log.get(..at).unwrap_or_default()));
            judge_commit(seen, bundles, (node, actor), (commit, log), (before, &mut *asked))?;
            judged_at.insert(commit.position, commit.clone());
        }
        if let Some(stood) = stood.as_mut() {
            for written in &commit.written {
                stood.insert((written.record.clone(), written.id.clone()), written.fields.clone());
            }
        }
    }
    Ok(())
}

/// The position past this log's last commit: how far it has come, however many of its rows a node still serves.
fn end_of(log: &[CommitRecord]) -> usize {
    log.last()
        .and_then(|last| usize::try_from(last.position).ok())
        .map_or(0, |last| last.saturating_add(1))
}

/// This log as this node's walk of it has seen it, from where that walk began. A node serves a record actor's log from
/// its latest checkpoint once the rows before it are taken out (S-LOG-10: on main in the commit that writes
/// `checkpoint/P`, under release A's gate once a stored file holds them, and from the checkpoint after a restore), so a
/// log can start at P past 0. Where the walk goes on (`walk_goes_on`: the log now overlaps the commits this node's
/// walk judged, each the same, or starts just past them, at a checkpoint at its first), the commits this node judged
/// before its first stand before it, each already held to its table. Anything else is the log as served, as before:
/// stricter, never looser. Nothing here is judged again under another state.
fn whole_log(
    seen: &dyn Sees,
    judged: &Judged,
    (node, actor): (u64, &str),
    log: Vec<CommitRecord>,
) -> Vec<CommitRecord> {
    let walked: Vec<&CommitRecord> = judged
        .get(&(node, actor.to_owned()))
        .map(|at| at.values().collect())
        .unwrap_or_default();
    let goes_on = walk_goes_on(
        (&walked, &log),
        (
            |one: &&CommitRecord| Some(one.position),
            |one: &CommitRecord| Some(one.position),
        ),
        |walked, now| *walked == now,
        || checkpoints_of(seen, (node, actor), log.first()),
    );
    let Some((kept, from)) = goes_on else {
        return log;
    };
    let mut whole: Vec<CommitRecord> = walked.into_iter().take(kept).cloned().collect();
    whole.extend(log.into_iter().skip(from));
    whole
}

/// Each record these commits wrote, as the last of them to write it left it.
fn fold(log: &[CommitRecord]) -> Stood {
    let mut stood = Stood::new();
    for written in log.iter().flat_map(|commit| &commit.written) {
        stood.insert((written.record.clone(), written.id.clone()), written.fields.clone());
    }
    stood
}

/// One commit of a node's log of an app actor, held to its bundle's table, under each roles its caller may have held
/// and the state its record stood in before it.
fn judge_commit(
    seen: &dyn Sees,
    bundles: &[Bundle],
    (node, actor): (u64, &str),
    (commit, log): (&CommitRecord, &[CommitRecord]),
    (stood, asked): (&Stood, &mut u64),
) -> Result<(), Unjudged> {
    // The kernel's own commit decides nothing of the app's policy (S-AUTH-04).
    let CommitCause::Move(cause) = commit.cause else {
        return Ok(());
    };
    let at = || format!("{actor} on node {node} at position {}", commit.position);
    let stored;
    let bundle = if let Some(bundle) = bundles.iter().find(|bundle| bundle.hash == commit.bundle) {
        Some(bundle)
    } else {
        stored = stored_bundle(actor, &commit.bundle, bundles);
        stored.as_ref()
    };
    let Some(bundle) = bundle else {
        return Err(Unjudged::Broken(format!(
            "{}: a {cause:?} move ({}) committed under bundle {}, which no table here holds",
            at(),
            commit.action.as_str(),
            commit.bundle
        )));
    };
    let table = table_of(bundle)?;
    // A timer's fire runs as the identity its arming commit stored, after any restart (S-AUTH-07), so a fire whose row
    // names anyone else breaks it, before the table is asked. Every commit is then held to the table as its own row
    // names its principal.
    if cause == Cause::TimerFire
        && let Some(armed) = commit
            .caused_by
            .and_then(|armed_at| log.iter().find(|one| one.position == armed_at))
        && armed.principal != commit.principal
    {
        return Err(Unjudged::Broken(format!(
            "{}: a timer's fire of {} ran as {:?}, where the commit that armed it, at position {}, stored {:?} \
             (S-AUTH-07)",
            at(),
            commit.action.as_str(),
            commit.principal,
            armed.position,
            armed.principal
        )));
    }
    let principal = &commit.principal;
    let who = principal.kind();
    let action = commit.action.as_str();
    let roles = |record: &str| -> Result<Vec<BTreeSet<String>>, Unjudged> {
        if !table.turns_on(who, record, action).0 {
            return Ok(vec![BTreeSet::new()]);
        }
        Ok(roles_seen(seen, actor, principal)?)
    };
    match &commit.refused {
        Some(reason @ (RefusedFor::PolicyRefused | RefusedFor::EngineError { .. })) => {
            let Some(record) = record_of(&bundle.app, &commit.action) else {
                return Err(Unjudged::Broken(format!(
                    "{}: {action} is no action of the {} bundle",
                    at(),
                    table.name
                )));
            };
            let held = roles(&record)?;
            let states = states_of_type(&bundle.app, &record, stood)?;
            let said = table.verdicts(principal, (&record, action), (&held, &states))?;
            *asked = asked.saturating_add(1);
            if let (false, Some(row)) = (said.contains_key(&Says::Refuse), said.get(&Says::Permit)) {
                return Err(Unjudged::Broken(format!(
                    "{}: a {cause:?} move, {who:?}'s {action} of a {record}, was refused {reason:?}, where the {} \
                     table permits it under every grant state and record state it may have been decided under ({})",
                    at(),
                    table.name,
                    row.because
                )));
            }
        }
        Some(RefusedFor::Guard { sentence }) => {
            if !table.guards_with(action, sentence.0.as_str()) {
                return Err(Unjudged::Broken(format!(
                    "{}: a {cause:?} move, {action}, was refused by a guard saying {:?}, which the {} bundle's text \
                     gives no guard of {action}",
                    at(),
                    sentence.0.as_str(),
                    table.name
                )));
            }
        }
        Some(_) => {}
        // A move that wrote nothing still committed as its caller: the table must permit it. A commit of no action the
        // bundle declares, under a move's cause, is the kernel's only where it carries a claim's fact, and moves no
        // record of the app; anything else of no declared action breaks it.
        None if commit.written.is_empty() => {
            let Some(record) = record_of(&bundle.app, &commit.action) else {
                if commit.claims.is_empty() {
                    return Err(Unjudged::Broken(format!(
                        "{}: a {cause:?} move of {action}, no action of the {} bundle, committed with no claim's \
                         fact",
                        at(),
                        table.name
                    )));
                }
                return Ok(());
            };
            let held = roles(&record)?;
            let states = states_of_type(&bundle.app, &record, stood)?;
            let said = table.verdicts(principal, (&record, action), (&held, &states))?;
            *asked = asked.saturating_add(1);
            if let (false, Some(row)) = (said.contains_key(&Says::Permit), said.get(&Says::Refuse)) {
                return Err(Unjudged::Broken(format!(
                    "{}: a {cause:?} move, {who:?}'s {action} of a {record}, committed writing nothing, where the {} \
                     table refuses it under every grant state and record state it may have been decided under ({})",
                    at(),
                    table.name,
                    row.because
                )));
            }
        }
        None => {
            for written in &commit.written {
                let record = written.record.as_str();
                let held = roles(record)?;
                let found = stood.get(&(written.record.clone(), written.id.clone()));
                let states = [state_of(&bundle.app, &written.record, found)?];
                let said = table.verdicts(principal, (record, action), (&held, &states))?;
                *asked = asked.saturating_add(1);
                if let (false, Some(row)) = (said.contains_key(&Says::Permit), said.get(&Says::Refuse)) {
                    return Err(Unjudged::Broken(format!(
                        "{}: a {cause:?} move, {who:?}'s {action}, wrote {record} {} from {:?}, where the {} table \
                         refuses it under every grant state it may have been decided under ({})",
                        at(),
                        written.id.as_str(),
                        states,
                        table.name,
                        row.because
                    )));
                }
            }
        }
    }
    Ok(())
}

/// The state a record stands in, as its status field says: absent where it has no fields.
fn state_of(app: &App, record: &Name, fields: Option<&BTreeMap<Name, Value>>) -> Result<State, String> {
    let Some(fields) = fields else {
        return Ok(State::Absent);
    };
    let Some(declared) = app.record(record) else {
        return Err(format!("{} is no record type of the app", record.as_str()));
    };
    if let Some(Value::Sum { variant, .. }) = fields.get(&declared.status) {
        return Ok(State::Status(variant.as_str().to_owned()));
    }
    Err(format!(
        "a {}'s status field, {}, holds no status",
        record.as_str(),
        declared.status.as_str()
    ))
}

/// Each state a record of this type stands in among these, or absent where none does: what a move of this type found,
/// where its commit doesn't say which record it moved (a refusal writes nothing).
fn states_of_type(app: &App, record: &str, stood: &Stood) -> Result<Vec<State>, String> {
    let mut states = vec![];
    for ((of, _), fields) in stood.iter().filter(|((of, _), _)| of.as_str() == record) {
        let state = state_of(app, of, Some(fields))?;
        if !states.contains(&state) {
            states.push(state);
        }
    }
    if states.is_empty() {
        states.push(State::Absent);
    }
    Ok(states)
}

/// Each state this record stood in from the log `floor` commits long to the end of `log`: for a client's ask, from the
/// last look before it was sent to the log as served now, what its move was decided on at the earliest and at the
/// latest; for a repeat, given the log before its position and that position as the floor, the one state it was.
fn states_since(
    app: &App,
    (record, id): (&str, &OpaqueId),
    log: &[CommitRecord],
    floor: usize,
) -> Result<Vec<State>, String> {
    let name = Name::parse(record).map_err(|why| format!("no record type {record}: {why:?}"))?;
    let mut fields: Option<BTreeMap<Name, Value>> = None;
    let mut states = vec![];
    if floor == 0 {
        states.push(State::Absent);
    }
    for commit in log {
        for written in commit
            .written
            .iter()
            .filter(|written| written.record == name && written.id == *id)
        {
            fields = Some(written.fields.clone());
        }
        let past = usize::try_from(commit.position).map_or(usize::MAX, |at| at.saturating_add(1));
        if past >= floor {
            let state = state_of(app, &name, fields.as_ref())?;
            if !states.contains(&state) {
                states.push(state);
            }
        }
    }
    // A log served shorter now than that look saw it: the state it ends at.
    if states.is_empty() {
        states.push(state_of(app, &name, fields.as_ref())?);
    }
    Ok(states)
}

/// Each set of roles this caller may have held as its move was decided, read from what the client saw, not from any
/// log: at most every role a grant the client asked for gave this caller, whether or not its answer came back, and at
/// least none, since a node decides under the grants it has adopted, which S-POLICY-04 lets lag the control log, and a
/// take may have come between. A role no grant the client asked for gave this caller, it can't have held, since a role
/// comes only from a grant (S-POLICY-03).
///
/// Whose grants those are is SPEC's rule, applied to what the client saw: "an agent acting for a person holds that
/// person's grants (roles and groups) at the authorizer, and none by its own id" (S-AUTH-08 and S-POLICY-03, Sesh's
/// decision 134, "I think it gets the person's roles."). Any other caller holds the grants that name it. An agent
/// acting for no one holds none.
fn roles_seen(seen: &dyn Sees, actor: &str, who: &Principal) -> Result<Vec<BTreeSet<String>>, String> {
    let named = if who.kind() == CallerKind::AgentForPerson {
        who.person()
    } else {
        Some(who.id())
    };
    let Some(named) = named else {
        return Ok(vec![BTreeSet::new()]);
    };
    let Ok(RunningScope::Actor(handle)) = mint_running(actor) else {
        return Err(format!("{actor} is no actor of an app"));
    };
    let control = format!("{}{CONTROL_ACTOR}", handle.app().app_key_prefix());
    let mut given = BTreeSet::new();
    for ask in seen.sent().into_iter().filter(|ask| ask.actor == control) {
        if let Ok(ControlRequest::Give { grant, .. }) = ControlRequest::from_bytes(&ask.body)
            && grant.holder == *named
            && let Grantable::Role(RoleRef(role)) = &grant.gives
        {
            given.insert(role.as_str().to_owned());
        }
    }
    Ok(vec![BTreeSet::new(), given])
}

/// The log of this actor that has come furthest of those a node holding a place for it serves, as that node's walk of
/// it saw it (`whole_log`): `Err` where one of them doesn't read, or sits on a disk a fault changed.
fn longest_log(seen: &dyn Sees, judged: &Judged, actor: &str) -> Result<Vec<CommitRecord>, String> {
    let mut longest: Option<(u64, Vec<CommitRecord>)> = None;
    for node in seen.nodes() {
        if !seen.held(node).iter().any(|one| one == actor) {
            continue;
        }
        if let Some(log) = seen.served_log(node, actor)? {
            let log: Vec<CommitRecord> = log.into_iter().map(|(_, commit)| commit).collect();
            if longest
                .as_ref()
                .is_none_or(|(_, longest)| end_of(&log) > end_of(longest))
            {
                longest = Some((node, log));
            }
        }
    }
    Ok(longest.map_or_else(Vec::new, |(node, log)| whole_log(seen, judged, (node, actor), log)))
}

/// One ask the client finished, held to its bundle's table by what its client heard: an applied move the table
/// refuses, a policy refusal of one it permits, and what a refusal names.
fn judge_heard(
    seen: &dyn Sees,
    (bundles, judged): (&[Bundle], &Judged),
    heard: &Heard,
    (floor, asked): (usize, &mut u64),
) -> Result<(), Unjudged> {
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
        return Err(Unjudged::Broken(format!(
            "{}: the client asked something of an app no table here holds",
            at()
        )));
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
        return Err(Unjudged::Broken(format!(
            "{}: the client's write of a {} app is in a form this invariant does not read, so it would pass unjudged",
            at(),
            table.name
        )));
    };
    let Ok((answer, _)) = MoveReply::reflecting(reply) else {
        return Err(Unjudged::Broken(format!(
            "{}: the answer to a move of the {} app is no move's reply, so it would pass unjudged",
            at(),
            table.name
        )));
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
    // Each roles its caller may have held and each state its record may have stood in as it was decided, read only
    // where a row turns on them.
    let (on_roles, on_state) = table.turns_on(who, &record, action);
    let held = if on_roles {
        roles_seen(seen, &heard.actor, &request.principal)?
    } else {
        vec![BTreeSet::new()]
    };
    let states = if on_state {
        let log = longest_log(seen, judged, &heard.actor).map_err(Unjudged::NotYet)?;
        // A log no node shows now, of an actor the client's ask found standing or moved, isn't the record's history:
        // it waits for a look that shows it.
        if log.is_empty() && (floor > 0 || matches!(answer, MoveReply::Applied { .. } | MoveReply::Replayed { .. })) {
            return Err(Unjudged::NotYet(format!("no node shows {}'s log now", heard.actor)));
        }
        match &answer {
            // A repeat was decided where its write committed, which may come before the client's last look: the state
            // the commits before that position left, and no later one (S-COMMIT-03).
            MoveReply::Replayed { position } => {
                let from_zero = log.first().is_none_or(|first| first.position == 0);
                let Some(before) = usize::try_from(*position)
                    .ok()
                    .filter(|_| from_zero)
                    .and_then(|position| log.get(..position))
                else {
                    return Err(Unjudged::NotYet(format!(
                        "no node shows {}'s log as far as {position}, where its repeat committed",
                        heard.actor
                    )));
                };
                states_since(&bundle.app, (&record, &request.record), before, before.len())?
            }
            _ => states_since(&bundle.app, (&record, &request.record), &log, floor)?,
        }
    } else {
        vec![State::Absent]
    };
    let said = table.verdicts(&request.principal, (&record, action), (&held, &states))?;
    *asked = asked.saturating_add(1);
    let (permits, refuses) = (said.get(&Says::Permit), said.get(&Says::Refuse));
    let told = heard_refusal(CallEnded::Replied(reply));
    match &answer {
        MoveReply::Applied { .. } | MoveReply::Replayed { .. } if permits.is_none() => Err(Unjudged::Broken(format!(
            "{}: {who:?}'s {action} of a {record} was heard {answer:?}, where the {} table refuses it under every \
             grant state and record state it may have been decided under ({})",
            at(),
            table.name,
            refuses.map_or("", |row| row.because)
        ))),
        MoveReply::Applied { .. } | MoveReply::Replayed { .. } => Ok(()),
        MoveReply::Refused {
            reason: reason @ (RefusedFor::PolicyRefused | RefusedFor::EngineError { .. }),
        } if refuses.is_none() => Err(Unjudged::Broken(format!(
            "{}: {who:?}'s {action} of a {record} was refused {reason:?}, where the {} table permits it under every \
             grant state and record state it may have been decided under ({})",
            at(),
            table.name,
            permits.map_or("", |row| row.because)
        ))),
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => {
            let Some(told) = told else {
                return Err(Unjudged::Broken(format!(
                    "{}: {who:?}'s {action} was refused by the policy, naming nothing",
                    at()
                )));
            };
            if told.refused_by != RefusedBy::NoStatement {
                return Err(Unjudged::Broken(format!(
                    "{}: {who:?}'s {action} was refused by the policy naming {:?}, where the {} bundle holds no \
                     forbid, so no statement refuses it",
                    at(),
                    told.refused_by,
                    table.name
                )));
            }
            let would = table.would_pass(action)?;
            // Who would pass is said of each kind once, in no order the promise names.
            let says_so = if let WouldLetThrough::Callers { who } = &told.would_pass {
                who.len() == would.len() && would.iter().all(|one| who.contains(one))
            } else {
                would.is_empty() && told.would_pass == WouldLetThrough::Nothing
            };
            if !says_so {
                return Err(Unjudged::Broken(format!(
                    "{}: {who:?}'s {action} was refused by the policy saying {:?} would pass, where the {} bundle's \
                     permits of {action} let {would:?} through",
                    at(),
                    told.would_pass,
                    table.name
                )));
            }
            Ok(())
        }
        MoveReply::Refused {
            reason: RefusedFor::Guard { sentence },
        } => {
            let named = matches!(&told, Some(told) if matches!(&told.refused_by,
                RefusedBy::Guard { action: of, sentence: said, .. } if of == &request.action && said == sentence));
            if !table.guards_with(action, sentence.0.as_str()) || !named {
                return Err(Unjudged::Broken(format!(
                    "{}: {who:?}'s {action} was refused by a guard saying {:?}, told as {told:?}, where the {} \
                     bundle's text gives {action}'s guards {:?}",
                    at(),
                    sentence.0.as_str(),
                    table.name,
                    table.guards
                )));
            }
            Ok(())
        }
        MoveReply::Refused { .. } => Ok(()),
        // Stopped before its key was looked up: nothing of its move ran and nothing was decided, by the policy or
        // anything else (DST findings 185), so it is no outcome a table names; what committed is its log's to judge.
        MoveReply::BeforeItsKey { .. } => Ok(()),
    }
}
