//! What the scenarios here share: a small app of its own whose moves take each type an app can declare, real nodes
//! running the one machine, and a shell that moves the bytes the production API asks it to and nothing else. Only
//! callers and issuers are outside the production code, as they are outside v2.
//!
//! An exchange is one HTTP request from arrival to answer. A script's requests run one at a time, each actor their turns
//! name asked through a node's door by the scenarios' one client, which waits under the seed's faults as a real caller
//! does, the holder deaths the seed draws besides; and its last part runs under the seed's faults. What must hold of
//! every row is held on every transition: a record's values are of the types its record declares, a record sits in the
//! actor of its own set, and a commit's principal has a kind only if a binding lists it.
use crate::Ending;
use crate::client::{self, Ask, Asks, Way};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem;
use std::sync::OnceLock;
use temper_api::{Api, ApiAnswer, ApiRequest, Asking, Turn};
use temper_check::gate::{bundle_hash, verdict_on};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::Grantable;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, POLICY_WORK, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Text, Time, Value};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveTable, Serving};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{CallEnded, ReadRequest};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::policy::{Authority, PolicyDoor};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::{MachineError, MakesMachine, Row};
use temper_policy::CedarDoor;
use temper_sim::{
    BundleStore, Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World as SimWorld,
};
use temper_step::TransitionTable;

/// Past the longest lease a seed can draw, and past the 20 s a caller's keepalive gives a silent peer.
const LEASE_PASSED_MS: u64 = 25_000;
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 4;
/// One ask in this many finds its actor's holder has just died.
const REPLACED_ONE_IN: usize = 8;
/// More turns than any exchange takes.
const MOST_ROUNDS: usize = 256;
/// How many of a run's exchanges are out at once under its faults.
const MOST_OUT: usize = 4;
/// How many of the workload's turns an ask waits under its faults before it counts as lost.
const MOST_TURNS_WAITING: usize = 100;
/// How many transitions a run's last part takes under its faults.
const STEPS_UNDER_FAULTS: usize = 3_000;
/// How many times a script asks after a deploy's answer, and how long it waits between, as before f974af4d7 (D's
/// restoration row 85): S-EVOLVE-03's deploy is answered once its barrier across the nodes is.
const DEPLOY_WAITS: usize = 240;
const DEPLOY_WAIT_MS: u64 = 1_000;
/// What every refusal of a credential's own worth says, which a good credential never hears.
const VERDICTS_ON_A_CREDENTIAL: [&str; 4] = ["bad_signature", "expired", "revoked", "unknown_issuer"];

/// What a binding here lists and a statement names.
pub const REVIEWER: &str = "reviewer";
pub const HELPER: &str = "helper";
/// What a binding lists and no statement of the app names.
pub const AUDITOR: &str = "auditor";
/// What the claim that names an agent's kind is called.
pub const AGENT_KIND_CLAIM: &str = "agent_kind";

/// The app the scenarios serve, before its marked part is written. `write` takes each type an app can declare, and each
/// goes to a field of the same name, so a commit shows what the input was read as. `total` keeps a text form, and `at`
/// comes from the commit. `review`, `checked` and `barred` are for an agent's kind to decide, each another way the
/// library has: a statement that permits a kind, a guard that reads one, and a statement that forbids one. `told` takes
/// a key named like the kind, which is no authority, and `make_tag` is another record's first move. `sign_up` gives a
/// value of a unique key, so it commits only once it holds its claim.
const SAMPLE_SPEC: &str = r#"
module tag_record {
  import temper.* from "./temper"

  type TagId = Id
  type Phase = | Standing
  type Row = { phase: Phase }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Tag", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [{ name: "make_tag", from: FirstMove }]

  pure def make_tag_guard(i: NoInput, c: Ctx): bool = true
  pure def make_tag_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Standing }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module account_record {
  import temper.* from "./temper"

  type AccountId = Id
  type Phase = | Standing
  type Row = { phase: Phase, email: str, nick: Opt[str] }
  type Msg = NoMsgs
  type Ask = NoAsks
  type SignUpIn = { email: str, nick: Opt[str] }

  pure val record: RecordDecl = { name: "Account", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [{ name: "sign_up", from: FirstMove }]
  pure val marks: List[Mark] = [AlternateId({ name: "by_email", fields: ["email"] })]

  pure def sign_up_guard(i: SignUpIn, c: Ctx): bool = true
  pure def sign_up_apply(i: SignUpIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Standing, email: i.email, nick: i.nick },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module note_record {
  import temper.* from "./temper"
  import tag_record as tag_record

  type NoteId = Id
  type Foreign_billing = ForeignId
  type Phase = Open | Closed
  type Urgency = Low | Within(int)
  type Place = { shelf: str, slot: Opt[int] }
  type Row = {
    phase: Phase,
    says: str,
    aside: Opt[str],
    count: Opt[int],
    twice: Opt[Opt[int]],
    tag: tag_record::TagId,
    also_tag: Opt[tag_record::TagId],
    billed_to: Foreign_billing,
    seen_by: User,
    urgency: Urgency,
    sizes: List[int],
    maybe_sizes: List[Opt[int]],
    labels: Set[str],
    weights: str -> int,
    place: Place,
    due: Time,
    wait: Millis,
    done: bool,
    total: int,
    at: Time,
    moved: int,
    said_kind: str,
  }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = {
    says: str,
    aside: Opt[str],
    count: Opt[int],
    twice: Opt[Opt[int]],
    tag: tag_record::TagId,
    also_tag: Opt[tag_record::TagId],
    billed_to: Foreign_billing,
    seen_by: User,
    urgency: Urgency,
    sizes: List[int],
    maybe_sizes: List[Opt[int]],
    labels: Set[str],
    weights: str -> int,
    place: Place,
    due: Time,
    wait: Millis,
    done: bool,
    total: int,
    at: Time,
  }
  type AmendIn = { aside: Opt[str] }
  type ToldIn = { agent_kind: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "review", from: Statuses([Open]) },
    { name: "checked", from: Statuses([Open]) },
    { name: "barred", from: Statuses([Open]) },
    { name: "told", from: Statuses([Open]) },
  ]
  pure val marks: List[Mark] = [
    KeepsTextForm("total"),
    KeyCommitTime({ move: "write", key: "at" }),
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: {
      phase: Open,
      says: i.says,
      aside: i.aside,
      count: i.count,
      twice: i.twice,
      tag: i.tag,
      also_tag: i.also_tag,
      billed_to: i.billed_to,
      seen_by: i.seen_by,
      urgency: i.urgency,
      sizes: i.sizes,
      maybe_sizes: i.maybe_sizes,
      labels: i.labels,
      weights: i.weights,
      place: i.place,
      due: i.due,
      wait: i.wait,
      done: i.done,
      total: i.total,
      at: i.at,
      moved: 0,
      said_kind: "",
    },
    follow: [],
  }
  pure def amend_guard(t: Row, i: AmendIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: AmendIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, aside: i.aside }, follow: [] }
  pure def review_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def review_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, moved: t.moved + 1 }, follow: [] }
  pure def checked_guard(t: Row, i: NoInput, c: Ctx): bool =
    require(agent_kind_is(c, "reviewer"), "Only a reviewer checks a note.")
  pure def checked_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, moved: t.moved + 1 }, follow: [] }
  pure def barred_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def barred_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, moved: t.moved + 1 }, follow: [] }
  pure def told_guard(t: Row, i: ToldIn, c: Ctx): bool = true
  pure def told_apply(t: Row, i: ToldIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, said_kind: i.agent_kind }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module sample {
  import temper.* from "./temper"
  import tag_record as tag_record
  import account_record as account_record
  import note_record as note_record

  pure val imports: List[ImportDecl] = [{ alias: "billing", app: "app-billing", published: [] }]
  pure val agent_kinds: List[str] = ["reviewer", "helper"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "amend", "checked", "told"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Note", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Tag", moves: ["make_tag"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Account", moves: ["sign_up"] }), when: Always },
    { decide: Permit, who: CallerAgentOfKind("reviewer"), what: MovesOf({ record: "Note", moves: ["review"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Note", moves: ["checked", "barred", "told"] }), when: Always },
    { decide: Forbid, who: CallerAgentOfKind("helper"), what: MovesOf({ record: "Note", moves: ["barred"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// A later version of a record the first version calls text, which calls it a number, and which has given `rewrite` to
/// another record: what a repeat of a first version's move finds if the bundle moves under it.
const LATER_SPEC: &str = r#"
module entry_record {
  import temper.* from "./temper"

  type EntryId = Id
  type Phase = | Standing
  type Row = { phase: Phase, says: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type RewriteIn = { says: int }

  pure val record: RecordDecl = { name: "Entry", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [{ name: "rewrite", from: FirstMove }]

  pure def rewrite_guard(i: RewriteIn, c: Ctx): bool = true
  pure def rewrite_apply(i: RewriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Standing, says: i.says }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = | Standing
  type Row = { phase: Phase, says: int }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: int }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [{ name: "write", from: FirstMove }]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Standing, says: i.says }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module later {
  import temper.* from "./temper"
  import entry_record as entry_record
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Entry", moves: ["rewrite"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// A first version of what [`LATER_SPEC`] follows.
const EARLIER_SPEC: &str = r#"
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = | Standing
  type Place = { shelf: str, slot: Opt[int] }
  type Row = { phase: Phase, says: str, place: Place }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str, place: Place }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "rewrite", from: Statuses([Standing]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { phase: Standing, says: i.says, place: i.place },
    follow: [],
  }
  pure def rewrite_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def rewrite_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, says: i.says, place: i.place },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module earlier {
  import temper.* from "./temper"
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "rewrite"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// A spec's whole text, its marked part written by the real generator.
pub(super) fn written(spec: &str) -> String {
    generate_marked_part(spec).expect("a spec here is one the generator takes")
}

/// A spec, through the one loader.
pub(super) fn loaded(text: &str) -> App {
    let files = [BundleFile {
        path: "spec.qnt".to_owned(),
        text: text.to_owned(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings).expect("the one loader takes a spec here").ir
}

/// The sample app's whole spec.
pub fn sample_bundle() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| written(SAMPLE_SPEC))
}

fn sample_app() -> &'static App {
    static HELD: OnceLock<App> = OnceLock::new();
    HELD.get_or_init(|| loaded(sample_bundle()))
}

/// The first version's whole spec.
pub fn earlier_bundle() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| written(EARLIER_SPEC))
}

fn earlier_app() -> &'static App {
    static HELD: OnceLock<App> = OnceLock::new();
    HELD.get_or_init(|| loaded(earlier_bundle()))
}

fn later_app() -> &'static App {
    static HELD: OnceLock<App> = OnceLock::new();
    HELD.get_or_init(|| loaded(&written(LATER_SPEC)))
}

/// What a node serves the sample app from, through the real door and Cedar's statements.
#[derive(Debug)]
pub struct Sample;
impl MoveTable for Sample {
    fn table() -> TransitionTable {
        TransitionTable::new(sample_app().clone())
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(sample_bundle().as_bytes()),
            control_position: 0,
        }
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        let door = CedarDoor::new(sample_app(), POLICY_WORK.value());
        Some((Box::new(door), Authority::default()))
    }
}
/// The one machine a node runs, for a run of the sample app.
pub type SampleNode = MachineFrom<Sample>;

/// What a node serves the two versions from. No version here runs under a door, so a person's move reaches its step
/// under either, and which table reads a move's input is all the versions differ by. It starts knowing the earlier, and
/// what a deploy names it finds in [`versions_store`].
#[derive(Debug)]
pub struct Versions;
impl MoveTable for Versions {
    fn table() -> TransitionTable {
        TransitionTable::new(earlier_app().clone())
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(earlier_bundle().as_bytes()),
            control_position: 0,
        }
    }
}
/// The one machine a node runs, for a run of the two versions.
pub type VersionsNode = MachineFrom<Versions>;

/// What a node's program finds of the two versions, as the IR's one encoder writes them: all of an app's bundles that a
/// verdict lets it load.
fn read_versions(_at: &str, _app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    let depth = || DepthLeft::of(RECURSION);
    let held = if bundle == bundle_hash(earlier_bundle().as_bytes()) {
        earlier_app()
    } else if bundle == later_hash() {
        later_app()
    } else {
        return None;
    };
    value_to_ir_bytes(held, depth(), depth())
        .ok()
        .map(|bytes| bytes.as_slice().to_vec())
}

fn versions_store() -> BundleStore {
    BundleStore {
        at: "where admission writes".to_owned(),
        read: read_versions,
    }
}

/// The hash of the later version.
pub fn later_hash() -> String {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| bundle_hash(written(LATER_SPEC).as_bytes())).clone()
}

/// Why a script ended early: what it asserted, or what the simulator's own checks found.
#[derive(Debug)]
pub enum Stop {
    Said(String),
    Sim(Failure),
}
impl From<String> for Stop {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}
impl From<&str> for Stop {
    fn from(said: &str) -> Self {
        Self::Said(said.to_owned())
    }
}
impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Sim(failure)
    }
}
impl From<MachineError> for Stop {
    fn from(error: MachineError) -> Self {
        Self::Said(format!("a form did not read: {}", error.0))
    }
}

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in these scenarios is a name")
}

/// What one answer may be, whatever the seed's faults did.
#[derive(Clone, Debug)]
pub enum Expect {
    /// A script says what it makes of this one.
    Anything,
    /// Its credential is good, so an outage is no verdict on it.
    GoodCredential,
    /// It never goes through. An outage may answer it too, with its own code.
    NeverGoes,
}

/// One request of a run's workload, with what its answer may be.
#[derive(Clone, Debug)]
pub struct Work {
    pub request: ApiRequest,
    pub expect: Expect,
}

impl Work {
    pub fn good(request: &ApiRequest) -> Self {
        Self {
            request: request.clone(),
            expect: Expect::GoodCredential,
        }
    }
    pub fn never(request: &ApiRequest) -> Self {
        Self {
            request: request.clone(),
            expect: Expect::NeverGoes,
        }
    }
}

enum At {
    Asking { asking: Asking, out: bool },
    Over(ApiAnswer),
    Abandoned,
}

struct Exchange {
    expect: Expect,
    at: At,
    tries: usize,
    /// How many of the workload's turns its ask has been out for.
    waited: usize,
    /// When on the run's clock its ask last went out.
    sent_ms: u64,
}

/// A shell's part of a run: it hears what the simulator says, moves each exchange on, and holds what must hold.
pub struct Shell {
    api: Api,
    draws: Schedule,
    out: Vec<Exchange>,
    work: VecDeque<Work>,
    unread: BTreeSet<(u64, String)>,
    /// What a transition's event found broken, for the next hook that can say so.
    broken: Option<String>,
    /// What no row of any log and no answer may ever hold.
    pub never_kept: Vec<String>,
    /// The kinds a commit's principal may have, which are what a binding here lists.
    pub kinds_listed: Vec<String>,
    /// The app whose record types a row is held to.
    declared: Option<&'static App>,
    /// How many commits were held to all that.
    pub commits_read: u64,
    /// The time as of the last transition, for what hears of none.
    clock_ms: u64,
}

impl Shell {
    fn new(seed: u64, declared: Option<&'static App>) -> Self {
        let mut keys = Schedule::stream(seed, "cluster-root-key");
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
        }
        Self {
            api: Api::new(KeyMaterial::from_bytes(bytes)),
            draws: Schedule::stream(seed, "real-app-inputs-nonces"),
            out: Vec::new(),
            work: VecDeque::new(),
            unread: BTreeSet::new(),
            broken: None,
            never_kept: Vec::new(),
            kinds_listed: Vec::new(),
            declared,
            commits_read: 0,
            clock_ms: 0,
        }
    }

    fn nonce(&mut self) -> Nonce {
        let mut bytes = [0; 12];
        for byte in &mut bytes {
            *byte = u8::try_from(self.draws.choose(256)).unwrap_or(0);
        }
        Nonce(bytes)
    }

    fn open(&mut self, request: &ApiRequest, expect: Expect, now_ms: u64) -> Result<usize, String> {
        let nonce = self.nonce();
        let turn = self.api.begin(request, now_ms, &nonce);
        self.out.push(Exchange {
            expect,
            at: At::Abandoned,
            tries: 0,
            waited: 0,
            sent_ms: 0,
        });
        let index = self.out.len() - 1;
        self.settle(index, turn, now_ms)?;
        Ok(index)
    }

    /// Moves one exchange on as far as it goes without an actor. The install gate runs here as the program does, on
    /// the bytes it was given and nothing else, with no tools named.
    fn settle(&mut self, index: usize, mut turn: Turn, now_ms: u64) -> Result<(), String> {
        loop {
            match turn {
                Turn::Ask(asking) => {
                    self.out[index].at = At::Asking { asking, out: false };
                    return Ok(());
                }
                Turn::Admit(asked) => {
                    let verdict = verdict_on(&asked.bundle, Vec::new());
                    turn = self.api.admitted(asked, Some(&verdict), now_ms);
                }
                Turn::Done(answer) => {
                    self.judge(index, &answer)?;
                    self.out[index].at = At::Over(answer);
                    return Ok(());
                }
            }
        }
    }

    fn judge(&self, index: usize, answer: &ApiAnswer) -> Result<(), String> {
        let shown = String::from_utf8_lossy(&answer.body).into_owned();
        if let Some(held) = self.never_kept.iter().find(|held| shown.contains(held.as_str())) {
            return Err(format!("an answer holds {held}: {shown}"));
        }
        match &self.out[index].expect {
            Expect::Anything => {}
            Expect::GoodCredential => {
                if VERDICTS_ON_A_CREDENTIAL
                    .iter()
                    .any(|code| code_of(answer).as_deref() == Some(*code))
                {
                    return Err(format!("a good credential was told {shown}"));
                }
            }
            Expect::NeverGoes => {
                if goes_through(answer) {
                    return Err(format!("what must never go through was answered {shown}"));
                }
            }
        }
        Ok(())
    }

    fn waiting_on(&self, actor: &str, body: &[u8]) -> Option<usize> {
        self.out.iter().position(
            |exchange| matches!(&exchange.at, At::Asking { asking, out: true } if asking.actor == actor && asking.body == body),
        )
    }

    fn reply_came(&mut self, actor: &str, body: &[u8], reply: Option<&[u8]>, now_ms: u64) -> Result<(), String> {
        let Some(index) = self.waiting_on(actor, body) else {
            return Ok(());
        };
        if let At::Asking { asking, .. } = mem::replace(&mut self.out[index].at, At::Abandoned) {
            let turn = self.api.heard(asking, reply, now_ms);
            self.settle(index, turn, now_ms)?;
        }
        Ok(())
    }

    /// An ask came to nothing: it goes again as it was, until it has gone too often.
    fn no_reply(&mut self, index: usize, now_ms: u64) -> Result<(), String> {
        self.out[index].tries += 1;
        if self.out[index].tries < ATTEMPTS {
            if let At::Asking { out, .. } = &mut self.out[index].at {
                *out = false;
            }
            return Ok(());
        }
        if let At::Asking { asking, .. } = mem::replace(&mut self.out[index].at, At::Abandoned) {
            let turn = self.api.heard(asking, CallEnded::MayHaveRun, now_ms);
            self.settle(index, turn, now_ms)?;
        }
        Ok(())
    }

    fn ready(&self) -> Vec<usize> {
        let at_rest = |(index, exchange): (usize, &Exchange)| {
            matches!(exchange.at, At::Asking { out: false, .. }).then_some(index)
        };
        self.out.iter().enumerate().filter_map(at_rest).collect()
    }

    fn still_out(&self) -> Vec<usize> {
        let waiting = |(index, exchange): (usize, &Exchange)| {
            matches!(exchange.at, At::Asking { out: true, .. }).then_some(index)
        };
        self.out.iter().enumerate().filter_map(waiting).collect()
    }

    /// How long this ask waits before it goes, which a claim's task says, since a claim that waits is asked about later.
    fn wait_of(&self, index: usize) -> u64 {
        match &self.out[index].at {
            At::Asking { asking, .. } => asking.wait_ms,
            At::Over(_) | At::Abandoned => 0,
        }
    }

    fn going(&mut self, index: usize) -> Option<(String, Vec<u8>)> {
        let clock_ms = self.clock_ms;
        let exchange = &mut self.out[index];
        if let At::Asking { asking, out } = &mut exchange.at {
            *out = true;
            exchange.sent_ms = clock_ms;
            return Some((asking.actor.clone(), asking.body.clone()));
        }
        None
    }

    fn answered(&self, index: usize) -> Option<&ApiAnswer> {
        match &self.out[index].at {
            At::Over(answer) => Some(answer),
            At::Asking { .. } | At::Abandoned => None,
        }
    }

    fn is_going(&self, index: usize) -> bool {
        matches!(self.out[index].at, At::Asking { .. })
    }

    fn hold(&mut self, actor: &str, rows: &[Row]) -> Result<(), String> {
        let holds = |row: &[u8], held: &str| row.windows(held.len()).any(|bytes| bytes == held.as_bytes());
        for (key, row) in rows {
            let at = String::from_utf8_lossy(key);
            if let Some(held) = self.never_kept.iter().find(|held| holds(row, held.as_str())) {
                return Err(format!("{actor}: the row under {at} holds {held}"));
            }
            if key.starts_with(LOG_PREFIX) {
                let commit = CommitRecord::from_row(row)
                    .map_err(|error| format!("{actor}: a row of its log does not read: {}", error.0))?;
                self.commits_read += 1;
                self.hold_commit(actor, &commit)?;
            }
        }
        Ok(())
    }

    /// A commit's principal has a kind only if a binding here lists it, a person has none, and each record it left is
    /// of the types its record declares, in the actor of its own set.
    fn hold_commit(&self, actor: &str, commit: &CommitRecord) -> Result<(), String> {
        let here = format!("{actor}, {} at position {}", commit.action.as_str(), commit.position);
        if let Some(kind) = commit.principal.agent_kind() {
            if commit.principal.kind() != CallerKind::AgentForPerson {
                return Err(format!("{here}: {:?} has an agent's kind", commit.principal));
            }
            if !self.kinds_listed.iter().any(|listed| listed == kind.as_str()) {
                return Err(format!("{here}: {:?} has a kind no binding lists", commit.principal));
            }
        }
        let Some(app) = self.declared else {
            return Ok(());
        };
        for written in &commit.written {
            let Some(record) = app.record(&written.record) else {
                continue;
            };
            let own_actor = actor_of_a_written_record(app, &written.record, written.id.as_str()).ok_or_else(|| {
                format!(
                    "{here}: it wrote {} under an id that names no parent",
                    written.id.as_str()
                )
            })?;
            if !actor.ends_with(&own_actor) {
                return Err(format!("{here}: it wrote {own_actor}, which is another actor's"));
            }
            for declared in &record.fields {
                if let Some(held) = written.fields.get(&declared.name)
                    && held.conforms_to(&declared.ty, DepthLeft::of(RECURSION)) != Ok(true)
                {
                    return Err(format!(
                        "{here}: {} holds {held:?}, which is no {:?}",
                        declared.name.as_str(),
                        declared.ty
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The actor a record's id names, read here and not asked of the kernel: a child's own part comes off the right of its id for
/// each parent its type declares, and what is left names the root's actor.
fn actor_of_a_written_record(app: &App, record: &Name, id: &str) -> Option<String> {
    let (mut set, mut id) = (record, id);
    while let Some(parent) = app.record(set).and_then(|declared| declared.parent.as_ref()) {
        id = id.rsplit_once('.')?.0;
        set = parent;
    }
    Some(name_at_the_door(set, id))
}

impl Scenario for Shell {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        for index in self.still_out() {
            self.out[index].waited += 1;
            if self.out[index].waited >= MOST_TURNS_WAITING {
                self.out[index].waited = 0;
                if let Err(broken) = self.no_reply(index, self.clock_ms) {
                    self.broken = Some(broken);
                }
            }
        }
        let going = self
            .out
            .iter()
            .filter(|exchange| matches!(exchange.at, At::Asking { .. }))
            .count();
        if going < MOST_OUT
            && let Some(next) = self.work.pop_front()
            && let Err(broken) = self.open(&next.request, next.expect, self.clock_ms)
        {
            self.broken = Some(broken);
        }
        let ready = self.ready();
        let index = *ready.get(rng.choose(ready.len().max(1)))?;
        let (actor, body) = self.going(index)?;
        Some(Request { actor, body })
    }

    fn heard(&mut self, event: &Event, world: &SimWorld<'_>) -> Result<(), String> {
        let now_ms = world.elapsed_ms();
        match event {
            Event::Answered { actor, body, reply, .. } => {
                self.reply_came(actor, body, Some(reply), now_ms)?;
            }
            Event::NotAnswered { actor, body, .. } => {
                if let Some(index) = self.waiting_on(actor, body) {
                    self.no_reply(index, now_ms)?;
                }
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
                && let Some(rows) = node.rows(&actor, b"")?
            {
                self.unread.remove(&(node.id(), actor.clone()));
                self.hold(&actor, &rows)?;
            }
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &SimWorld<'_>) -> Result<(), String> {
        self.clock_ms = world.elapsed_ms();
        self.broken.take().map_or(Ok(()), Err)
    }

    fn done(&self, _world: &SimWorld<'_>) -> bool {
        self.work.is_empty() && !self.out.iter().any(|exchange| matches!(exchange.at, At::Asking { .. }))
    }
}

/// One run: a real cluster, and the shell that moves bytes through it.
pub struct World<N: MakesMachine> {
    pub sim: Sim<N>,
    pub shell: Shell,
    turns: Schedule,
    next_key: u64,
    /// The platform's issuer, as a cluster's first start recorded it.
    pub platform: Issuer,
}

impl<N: MakesMachine> World<N> {
    fn start(seed: u64, declared: Option<&'static App>, store: Option<BundleStore>) -> Result<Self, Stop> {
        let mut shell = Shell::new(seed, declared);
        let options = Options {
            steps: STEPS_UNDER_FAULTS,
            store,
            ..Options::default()
        };
        let sim = Sim::<N>::start(seed, options, &mut shell)?;
        let platform = Issuer::drawn(seed, "https://operator.example/", 1);
        let mut world = Self {
            sim,
            shell,
            turns: Schedule::stream(seed, "real-app-inputs"),
            next_key: 0,
            platform,
        };
        let recorded = PlatformRequest {
            key: world.key(),
            action: PlatformAction::RecordPlatformIssuer,
            input: vec![
                (field::ISSUER.to_owned(), text(&world.platform.name)),
                (field::KEYS.to_owned(), world.platform.keys_value()),
            ],
            principal: the_platform(),
            verified_under: None,
        };
        let ended = world.ask(CLUSTER_LOG, &recorded.to_bytes()?)?;
        let Some((_, CallEnded::Replied(reply))) = ended.as_ref().and_then(Event::call_ended) else {
            return Err("the cluster's first start got no answer from the cluster's platform log".into());
        };
        match PlatformReply::from_bytes(reply)? {
            PlatformReply::Applied { .. } => Ok(world),
            other => Err(format!("the cluster's first start did not record its platform issuer: {other:?}").into()),
        }
    }

    fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    pub fn now_ms(&self) -> u64 {
        self.sim.world().elapsed_ms()
    }

    fn up(&self) -> Vec<u64> {
        let world = self.sim.world();
        world.nodes().iter().map(NodeView::id).collect()
    }

    /// A POST under a key of its own, and this credential if it presents one.
    pub fn post(&mut self, path: &str, credential: Option<&str>, body: &str) -> ApiRequest {
        let key = self.key();
        let mut headers = vec![("Idempotency-Key".to_owned(), format!("key-{key}"))];
        if let Some(credential) = credential {
            headers.push(("Authorization".to_owned(), format!("Bearer {credential}")));
        }
        ApiRequest {
            method: "POST".to_owned(),
            path: path.to_owned(),
            headers,
            body: body.as_bytes().to_vec(),
        }
    }

    /// A GET, under this credential if it presents one.
    pub fn get(&self, path: &str, credential: Option<&str>) -> ApiRequest {
        let headers = credential.map(|credential| ("Authorization".to_owned(), format!("Bearer {credential}")));
        ApiRequest {
            method: "GET".to_owned(),
            path: path.to_owned(),
            headers: headers.into_iter().collect(),
            body: Vec::new(),
        }
    }

    /// From here on the API finds what a bundle it was not started with lowers to here, as `temper-serve` finds a version
    /// deployed while it ran in admission's store.
    pub fn api_finds_others_in(&mut self, finds: Box<dyn temper_api::FindsBundles>) {
        self.shell.api.find_others_in(finds);
    }

    /// From here on the API holds what this bundle lowers to, as a node's program holds what the verdict it serves holds.
    pub fn api_holds(&mut self, bundle: &str) {
        self.shell
            .api
            .hold(&bundle_hash(bundle.as_bytes()), loaded(bundle), None);
    }

    /// One ask of an actor, through a node's door as a node's shell asks it, by the scenarios' one client (decision
    /// 164 (h)), and how its last try ended, if anything was heard of it.
    fn ask(&mut self, actor: &str, body: &[u8]) -> Result<Option<Event>, Stop> {
        let ask = Ask {
            way: Way::Door,
            is: Asks::of(body),
            actor,
            body,
        };
        Ok(client::ask(&mut self.sim, &mut self.shell, ask)?.ended)
    }

    /// This exchange's next ask, after the wait its turn names, by the one client, its actor's holder dying first as the
    /// seed likes; then the API hears how it ended, as a node's shell tells it, at the time it ended: nothing heard may
    /// have run. While it is asked, the exchange is no ask of the workload's to send or to hear.
    fn ask_next(&mut self, index: usize) -> Result<(), Stop> {
        let wait_ms = self.shell.wait_of(index);
        let At::Asking { asking, out: false } = mem::replace(&mut self.shell.out[index].at, At::Abandoned) else {
            return Err("an exchange was asked on with no ask of its own ready".into());
        };
        client::wait(&mut self.sim, &mut self.shell, wait_ms)?;
        if self.turns.choose(REPLACED_ONE_IN) == 0 {
            self.holder_dies(&asking.actor)?;
        }
        let ended = self.ask(&asking.actor, &asking.body)?;
        let ended = ended
            .as_ref()
            .and_then(Event::call_ended)
            .map_or(CallEnded::MayHaveRun, |(_, ended)| ended);
        let now_ms = self.now_ms();
        let turn = self.shell.api.heard(asking, ended, now_ms);
        self.shell.settle(index, turn, now_ms).map_err(Stop::Said)
    }

    /// The node that holds this actor, whose copy of its log is the longest.
    fn holder(&self, actor: &str) -> Result<Option<u64>, Stop> {
        let world = self.sim.world();
        let mut best = None;
        for node in world.nodes() {
            if node.ready(actor) {
                let held = node
                    .rows(actor, LOG_PREFIX)
                    .map_err(Stop::Said)?
                    .map_or(0, |rows| rows.len());
                if best.is_none_or(|(most, _)| held >= most) {
                    best = Some((held, node.id()));
                }
            }
        }
        Ok(best.map(|(_, node)| node))
    }

    /// The holder dies, its lease runs out on the others, and it comes back.
    pub fn holder_dies(&mut self, actor: &str) -> Result<(), Stop> {
        let Some(holder) = self.holder(actor)? else {
            return Ok(());
        };
        let others: Vec<u64> = self.up().into_iter().filter(|node| *node != holder).collect();
        self.sim.apply(Step::Crash(holder), &mut self.shell)?;
        self.sim.pass(LEASE_PASSED_MS, &others, &mut self.shell)?;
        self.sim.apply(Step::Boot(holder), &mut self.shell)?;
        self.sim.drive(&mut self.shell, |_| true, |_| false)?;
        Ok(())
    }

    /// The later version, deployed through the app's control actor as far as its answer (S-EVOLVE-03), which comes once
    /// its barrier across this run's nodes has: the script asks after it, the seed's schedule running between, faults and
    /// all. A route refuses a new version until the evolution check lands, so this asks the actor as the route would. The
    /// verdict is what admission's tools wrote of it, made beforehand and read as a store holds it. Only an owner may
    /// deploy (S-POLICY-09), so it asks as the app's owner, the one its control actor's grants name: the person who made
    /// it.
    pub fn deploys_the_later_version(&mut self, actors: &str) -> Result<(), Stop> {
        let control = format!("{actors}{CONTROL_ACTOR}");
        let ControlReply::Grants { grants, .. } = self.of_control(&control, &ControlRequest::Grants)? else {
            return Err("the app's control actor did not say its grants".into());
        };
        let Some(owner) = grants.into_iter().find(|one| one.gives == Grantable::Ownership) else {
            return Err("the app's control actor names no owner".into());
        };
        let person = Principal::verified(CallerKind::Person, owner.holder.clone(), Some(owner.holder));
        let versions = THIS_RELEASE;
        let propose = ControlRequest::Propose {
            bundle: later_hash(),
            parent: bundle_hash(earlier_bundle().as_bytes()),
            principal: person.clone(),
            key: "propose-the-later-version".to_owned(),
        };
        let ControlReply::Proposed { position: proposal } = self.of_control(&control, &propose)? else {
            return Err("a proposal of the later version was not journaled".into());
        };
        let bundle = later_hash();
        let verdict = format!(
            "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
            versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
        );
        let end = ControlRequest::EndAdmission { proposal, verdict };
        if !matches!(
            self.of_control(&control, &end)?,
            ControlReply::Admission {
                outcome: AdmissionOutcome::Admitted
            }
        ) {
            return Err("a verdict that admits the later version did not end its admission Admitted".into());
        }
        let deploy = ControlRequest::Deploy {
            proposal,
            principal: person.clone(),
            key: "deploy-the-later-version".to_owned(),
        };
        let position = match self.of_control(&control, &deploy)? {
            ControlReply::Committed { position } => position,
            other => return Err(format!("a deploy of an admitted version answered {other:?}").into()),
        };
        for _ in 0..DEPLOY_WAITS {
            match self.of_control(&control, &ControlRequest::AnswerOf { deploy: position })? {
                ControlReply::Answered { .. } => return Ok(()),
                ControlReply::Waiting { .. } => client::wait(&mut self.sim, &mut self.shell, DEPLOY_WAIT_MS)?,
                other => return Err(format!("a deploy's answer was asked for: {other:?}").into()),
            }
        }
        Err("the deploy of the later version was never answered".into())
    }

    fn of_control(&mut self, control: &str, request: &ControlRequest) -> Result<ControlReply, Stop> {
        let body = request
            .to_bytes()
            .map_err(|why| format!("a control request has no form: {why:?}"))?;
        let ended = self.ask(control, &body)?;
        let Some((_, CallEnded::Replied(reply))) = ended.as_ref().and_then(Event::call_ended) else {
            return Err(format!("{request:?} got no answer").into());
        };
        Ok(ControlReply::from_bytes(reply).map_err(|why| format!("a control reply does not read: {why:?}"))?)
    }

    /// Every node goes down and comes back, so every actor's next start is a new one.
    pub fn every_node_restarts(&mut self) -> Result<(), Stop> {
        let nodes = self.up();
        for node in &nodes {
            self.sim.apply(Step::Crash(*node), &mut self.shell)?;
        }
        for node in &nodes {
            self.sim.apply(Step::Boot(*node), &mut self.shell)?;
        }
        self.sim.pass(LEASE_PASSED_MS, &nodes, &mut self.shell)?;
        Ok(())
    }

    /// One request, to its answer.
    pub fn http(&mut self, request: &ApiRequest) -> Result<ApiAnswer, Stop> {
        let now_ms = self.now_ms();
        let index = self.shell.open(request, Expect::Anything, now_ms).map_err(Stop::Said)?;
        self.answer_of(index)
    }

    /// Runs this exchange to its answer, one ask at a time.
    fn answer_of(&mut self, index: usize) -> Result<ApiAnswer, Stop> {
        for _ in 0..MOST_ROUNDS {
            if let Some(answer) = self.shell.answered(index) {
                return Ok(answer.clone());
            }
            if !self.shell.is_going(index) {
                return Err("an exchange ended with no answer".into());
            }
            self.ask_next(index)?;
        }
        Err("a request asked more than any takes".into())
    }

    /// One request again and again, as a caller whose answer never came would, until it hears something but an outage.
    pub fn http_until_told(&mut self, request: &ApiRequest) -> Result<ApiAnswer, Stop> {
        let mut answer = self.http(request)?;
        for _ in 0..ATTEMPTS {
            if answer.status != 503 {
                return Ok(answer);
            }
            client::wait(&mut self.sim, &mut self.shell, LEASE_PASSED_MS)?;
            answer = self.http(request)?;
        }
        Ok(answer)
    }

    /// What a read of a log costs, which this makes sure a node holds. A read of what a log may not take, so it can
    /// never write.
    fn platform_touch() -> Result<Vec<u8>, Stop> {
        let touch = PlatformRequest {
            key: 0,
            action: PlatformAction::ReadPlatformIssuer,
            input: vec![],
            principal: the_platform(),
            verified_under: None,
        };
        Ok(touch.to_bytes()?)
    }

    /// A read of this actor by the one client, which must reach its handler before any node can be said to hold what it
    /// was asked of: one that never ran, may have run or was never heard of is said as it ended.
    fn read_reaches(&mut self, actor: &str, body: &[u8]) -> Result<(), Stop> {
        let ended = self.ask(actor, body)?;
        match ended.as_ref().and_then(Event::call_ended) {
            Some((_, CallEnded::Replied(_) | CallEnded::HandlerFailed)) => Ok(()),
            Some((_, how)) => Err(format!("a read of {actor} reached no handler: it ended {how:?}").into()),
            None => Err(format!("a read of {actor} was never heard of").into()),
        }
    }

    /// The commits of a platform log, as its holder has them.
    pub fn commits(&mut self, log: &str) -> Result<Vec<CommitRecord>, Stop> {
        self.read_reaches(log, &Self::platform_touch()?)?;
        let Some(holder) = self.holder(log)? else {
            return Err(format!("{log} answered and no node holds it").into());
        };
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|node| node.id() == holder)
            .map(|node| node.rows(log, LOG_PREFIX))
            .transpose()
            .map_err(Stop::Said)?
            .flatten()
            .unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    /// The commits of this record's actor, as its holder has them. A node that has restarted has no place for an actor
    /// until something reaches it, so a read goes first, which writes nothing. An actor nothing has moved has none.
    pub fn log_of(&mut self, actor: &str) -> Result<Vec<CommitRecord>, Stop> {
        let touch = ReadRequest {
            record: name("Note"),
            id: opaque("touch"),
            principal: the_platform(),
        };
        self.read_reaches(actor, &touch.to_bytes()?)?;
        let Some(holder) = self.holder(actor)? else {
            return Ok(vec![]);
        };
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|node| node.id() == holder)
            .map(|node| node.rows(actor, LOG_PREFIX))
            .transpose()
            .map_err(Stop::Said)?
            .flatten()
            .unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    /// How long each of these logs is now.
    pub fn lengths(&mut self, logs: &[&str]) -> Result<Vec<usize>, Stop> {
        let mut lengths = vec![];
        for log in logs {
            lengths.push(self.commits(log)?.len());
        }
        Ok(lengths)
    }

    /// A tenant, as the platform's credential makes one.
    pub fn tenant(&mut self) -> Result<Tenant, Stop> {
        let credential = self.platform_credential();
        let request = self.post("/tenants", Some(&credential), "{}");
        let answer = self.http(&request)?;
        goes(&answer, "a tenant, under the platform's credential")?;
        let id = said(&answer, "tenant").ok_or("a new tenant's answer names no tenant")?;
        let log = said(&answer, "log").ok_or("a new tenant's answer names no log")?;
        Ok(Tenant { id, log })
    }

    pub fn platform_credential(&self) -> String {
        self.platform.signed(&Claims::of("platform", "operator", self.now_ms()))
    }

    /// A binding's request, with these more of its fields, each already written.
    pub fn bind_request(
        &mut self,
        tenant: &Tenant,
        issuer: &Issuer,
        audience: &str,
        more: &[(&str, &str)],
    ) -> ApiRequest {
        let credential = self.platform_credential();
        let path = format!("/tenants/{}/issuers", tenant.id);
        self.post(&path, Some(&credential), &bind_body(issuer, audience, more))
    }

    /// Binds a pair in a tenant.
    pub fn bind(
        &mut self,
        tenant: &Tenant,
        issuer: &Issuer,
        audience: &str,
        more: &[(&str, &str)],
    ) -> Result<(), Stop> {
        let request = self.bind_request(tenant, issuer, audience, more);
        let answer = self.http(&request)?;
        goes(&answer, &format!("{}'s binding of {audience}", issuer.name))
    }

    /// An app this credential makes, and its id.
    pub fn app_by(&mut self, credential: &str, readable: &str) -> Result<String, Stop> {
        let request = self.post(
            "/apps",
            Some(credential),
            &format!(r#"{{"readable_name":"{readable}"}}"#),
        );
        let answer = self.http(&request)?;
        goes(&answer, &format!("the app {readable}"))?;
        said(&answer, "app").ok_or_else(|| Stop::from("a new app's answer names no app"))
    }

    /// An app this credential makes, with this bundle admitted and deployed.
    pub fn installed(&mut self, credential: &str, bundle: &str) -> Result<String, Stop> {
        let app = self.app_by(credential, "sample")?;
        let request = self.post(&format!("/apps/{app}/bundles"), Some(credential), bundle);
        let answer = self.http(&request)?;
        goes(&answer, "the owner's proposal of the app's bundle")?;
        if said(&answer, "bundle").as_deref() != Some(bundle_hash(bundle.as_bytes()).as_str()) {
            return Err(format!("a proposal answered {}", shown(&answer)).into());
        }
        Ok(app)
    }

    /// This program serves this bundle's IR, as `temper-serve` hands it what a verdict holds.
    pub fn holds_ir(&mut self, bundle: &str, app: App) {
        self.shell.api.hold(&bundle_hash(bundle.as_bytes()), app, None);
    }

    /// As long as a lease and a silent peer's keepalive take to pass, with every node up.
    pub fn time_passes(&mut self) -> Result<(), Stop> {
        let up = self.up();
        self.sim.pass(LEASE_PASSED_MS, &up, &mut self.shell)?;
        Ok(())
    }

    /// The rest of the run, under the seed's faults, then with them over and everything still out answered.
    pub fn under_faults(&mut self, work: Vec<Work>) -> Result<(), Stop> {
        self.shell.work = work.into();
        self.sim.run(&mut self.shell)?;
        self.sim.quiet(&mut self.shell)?;
        self.shell.work.clear();
        self.finish_what_is_out()
    }

    /// Each exchange still going, one at a time to its answer by the one client. The asks still out are first given
    /// the rest of a node's promise to their caller, from when each was sent, as the one client gives an ask
    /// (`client::hear_ends`), the seed's schedule running; one the one client would ask again after that end (a read
    /// after any failure, a write after it never ran, a write under its key after it may have) it asks again, by
    /// `client::ask`. Each exchange's API then hears its ask's last end, at the time it came, or that it may have run
    /// if none came. Meanwhile every exchange is out of the workload's reach, so none is sent but by the one client.
    fn finish_what_is_out(&mut self) -> Result<(), Stop> {
        let mut going = vec![];
        for index in 0..self.shell.out.len() {
            if self.shell.is_going(index) {
                going.push((index, mem::replace(&mut self.shell.out[index].at, At::Abandoned)));
            }
        }
        let sent: Vec<(String, Vec<u8>, u64)> = going
            .iter()
            .filter_map(|(index, at)| match at {
                At::Asking { asking, out: true } => {
                    Some((asking.actor.clone(), asking.body.clone(), self.shell.out[*index].sent_ms))
                }
                At::Asking { .. } | At::Over(_) | At::Abandoned => None,
            })
            .collect();
        let out: Vec<client::Out<'_>> = sent
            .iter()
            .map(|(actor, body, sent_ms)| (actor.as_str(), body.as_slice(), *sent_ms))
            .collect();
        let mut ends = client::hear_ends(&mut self.sim, &mut self.shell, &out)?.into_iter();
        for (index, at) in going {
            let At::Asking { asking, out } = at else {
                continue;
            };
            if out {
                let mut ended = ends.next().flatten();
                // What the one client would ask again, having heard that of its own try, it asks again.
                if client::may_ask_again(Asks::of(&asking.body), ended.as_ref().map(|(event, _)| event)) {
                    let again = self.ask(&asking.actor, &asking.body)?;
                    let now_ms = self.now_ms();
                    ended = again.map(|event| (event, now_ms));
                }
                let at_ms = ended.as_ref().map_or_else(|| self.now_ms(), |(_, at_ms)| *at_ms);
                let how = ended
                    .as_ref()
                    .and_then(|(event, _)| event.call_ended())
                    .map_or(CallEnded::MayHaveRun, |(_, how)| how);
                let turn = self.shell.api.heard(asking, how, at_ms);
                self.shell.settle(index, turn, at_ms).map_err(Stop::Said)?;
            } else {
                self.shell.out[index].at = At::Asking { asking, out: false };
            }
            self.answer_of(index)?;
        }
        Ok(())
    }
}

/// A run of one script over the sample app, as an ending.
pub fn ran(seed: u64, script: impl FnOnce(&mut World<SampleNode>) -> Result<(), Stop>) -> Ending {
    ran_on(seed, Some(sample_app()), None, script)
}

/// A run of one script over the two versions, as an ending.
pub fn ran_on_versions(seed: u64, script: impl FnOnce(&mut World<VersionsNode>) -> Result<(), Stop>) -> Ending {
    ran_on(seed, None, Some(versions_store()), script)
}

pub(super) fn ran_on<N: MakesMachine>(
    seed: u64,
    declared: Option<&'static App>,
    store: Option<BundleStore>,
    script: impl FnOnce(&mut World<N>) -> Result<(), Stop>,
) -> Ending {
    let mut world = match World::<N>::start(seed, declared, store) {
        Ok(world) => world,
        Err(stop) => return ending_of(String::new(), stop),
    };
    let went = script(&mut world);
    let trace = world.sim.trace_hash();
    match went {
        Ok(()) => Ending::passed(trace),
        Err(stop) => ending_of(trace, stop),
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

/// The platform, as what first starts a cluster runs as.
fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

/// A tenant, as its answer named it.
#[derive(Clone, Debug)]
pub struct Tenant {
    pub id: String,
    pub log: String,
}

/// What a binding that signs people in says of it, one of a binding's fields.
pub const SIGNS_PEOPLE: (&str, &str) = (field::SIGNS_PEOPLE_IN, "true");
/// What a binding's field of kinds is called.
pub const AGENT_KINDS: &str = field::AGENT_KINDS;

/// What binds a pair, as an operator's request says it.
pub fn bind_body(issuer: &Issuer, audience: &str, more: &[(&str, &str)]) -> String {
    let mut parts = vec![
        format!(r#""issuer":"{}""#, issuer.name),
        format!(r#""audience":"{audience}""#),
        format!(r#""keys":[{}]"#, issuer.key_json()),
    ];
    parts.extend(more.iter().map(|(key, value)| format!(r#""{key}":{value}"#)));
    format!("{{{}}}", parts.join(","))
}

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            let index = (bits >> (18 - 6 * at)) & 63;
            out.push(char::from(LETTERS[usize::try_from(index).unwrap_or(0)]));
        }
    }
    out
}

/// A text as a credential's pieces write it, for what forges one.
pub fn base64url_of(bytes: &[u8]) -> String {
    base64url(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An issuer: a program outside v2, with a key of its own. v2 only ever verifies what this signs.
#[derive(Clone, Debug)]
pub struct Issuer {
    pub name: String,
    pub kid: String,
    signing: SigningKey,
}

impl Issuer {
    /// An issuer by this name, with a key the seed draws for this name and version.
    pub fn drawn(seed: u64, called: &str, version: u64) -> Self {
        let mut draws = Schedule::stream(seed, &format!("{called}/{version}"));
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return Self {
                    name: called.to_owned(),
                    kid: format!("k{version}"),
                    signing,
                };
            }
        }
    }

    fn point(&self) -> (String, String) {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        (hex(x), hex(y))
    }

    /// The one key it publishes, as a platform log holds a key.
    fn keys_value(&self) -> Value {
        let (x, y) = self.point();
        Value::List(vec![Value::Record(
            BTreeMap::from([
                (name("kid"), text(&self.kid)),
                (name("crv"), text("P-256")),
                (name("x"), text(&x)),
                (name("y"), text(&y)),
            ])
            .into(),
        )])
    }

    /// The one key it publishes, as a request says it.
    fn key_json(&self) -> String {
        let (x, y) = self.point();
        format!(r#"{{"kid":"{}","crv":"P-256","x":"{x}","y":"{y}"}}"#, self.kid)
    }

    /// What it signs: header, then claims, then signature, under its own key.
    pub fn signed(&self, claims: &Claims) -> String {
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, self.kid);
        self.signed_as_given(&header, &claims.json(&self.name))
    }

    /// Whatever these two say, as they are, under its own key.
    pub fn signed_as_given(&self, header: &str, payload: &str) -> String {
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

/// A credential's claims. The issuer's name is always its `iss`.
#[derive(Clone, Debug)]
pub struct Claims {
    audience: String,
    subject: String,
    /// Seconds, on the clock a door reads in milliseconds.
    expires: u64,
    client_id: Option<String>,
    /// Any others it says, each as text.
    also: Vec<(String, String)>,
}

impl Claims {
    /// Good for an hour from `now_ms`.
    pub fn of(audience: &str, subject: &str, now_ms: u64) -> Self {
        Self {
            audience: audience.to_owned(),
            subject: subject.to_owned(),
            expires: now_ms / 1_000 + 3_600,
            client_id: None,
            also: vec![],
        }
    }

    pub fn by_program(mut self, client_id: &str) -> Self {
        self.client_id = Some(client_id.to_owned());
        self
    }

    pub fn saying(mut self, claim: &str, value: &str) -> Self {
        self.also.push((claim.to_owned(), value.to_owned()));
        self
    }

    fn json(&self, issuer: &str) -> String {
        let mut parts = vec![
            format!(r#""iss":"{issuer}""#),
            format!(r#""aud":"{}""#, self.audience),
            format!(r#""sub":"{}""#, self.subject),
            format!(r#""exp":{}"#, self.expires),
        ];
        if let Some(client_id) = &self.client_id {
            parts.push(format!(r#""client_id":"{client_id}""#));
        }
        parts.extend(self.also.iter().map(|(claim, value)| format!(r#""{claim}":"{value}""#)));
        format!("{{{}}}", parts.join(","))
    }
}

/// What every actor of an app is called under, from a receipt that names this one of them.
pub fn actors_in(answer: &ApiAnswer, own: &str) -> Result<String, Stop> {
    let actor = said(answer, "actor").ok_or_else(|| format!("no receipt: {}", shown(answer)))?;
    let prefix = actor
        .strip_suffix(own)
        .ok_or_else(|| format!("{actor} is no actor of {own}"))?;
    Ok(prefix.to_owned())
}

/// A move's path.
pub fn move_path(app: &str, set: &str, id: &str, action: &str) -> String {
    format!("/apps/{app}/tdata/{set}('{id}')/App.{action}")
}

fn after_key<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!(r#""{key}""#);
    let after = &body[body.find(&needle)? + needle.len()..];
    Some(after.trim_start().strip_prefix(':')?.trim_start())
}

/// The text an answer's JSON holds under this key.
pub fn said(answer: &ApiAnswer, key: &str) -> Option<String> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let rest = after_key(body, key)?.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}

/// The number an answer's JSON holds under this key.
pub fn number(answer: &ApiAnswer, key: &str) -> Option<u64> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let rest = after_key(body, key)?;
    let digits = rest.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(rest.len());
    rest[..digits].parse().ok()
}

/// A refusal's typed reason.
pub fn code_of(answer: &ApiAnswer) -> Option<String> {
    said(answer, "code")
}

pub fn goes_through(answer: &ApiAnswer) -> bool {
    (200..300).contains(&answer.status)
}

pub fn shown(answer: &ApiAnswer) -> String {
    format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body))
}

/// That this went through.
pub fn goes(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if goes_through(answer) {
        return Ok(());
    }
    Err(format!("{what} should have gone through, and got {}", shown(answer)).into())
}

/// That this was refused, in the caller's terms and with this typed reason.
pub fn refused(answer: &ApiAnswer, code: &str, what: &str) -> Result<(), Stop> {
    if (400..500).contains(&answer.status) && code_of(answer).as_deref() == Some(code) {
        return Ok(());
    }
    Err(format!("{what} should have been refused as {code}, and got {}", shown(answer)).into())
}

/// That this was refused by its action's schema, naming this key, and for this reason.
pub fn refused_on_key(answer: &ApiAnswer, key: &str, reason: &str, what: &str) -> Result<(), Stop> {
    refused(answer, "bad_input", what)?;
    let body = String::from_utf8_lossy(&answer.body);
    if body.contains(key) && body.contains(reason) {
        return Ok(());
    }
    Err(format!("{what} should have named {key} and {reason}, and got {}", shown(answer)).into())
}

/// A sum's value, of this variant and no payload.
pub fn variant(word: &str) -> Value {
    Value::Sum {
        variant: name(word),
        payload: None,
    }
}

/// A sum's value, of this variant and this payload.
pub fn holding(word: &str, payload: Value) -> Value {
    Value::Sum {
        variant: name(word),
        payload: Some(Box::new(payload)),
    }
}

pub fn none() -> Value {
    variant("None")
}

pub fn some(payload: Value) -> Value {
    holding("Some", payload)
}

pub fn int(number: i128) -> Value {
    Value::Int(Int::from_i128(number))
}

pub fn text(words: &str) -> Value {
    Value::Text(Text::new(words))
}

pub fn opaque(id: &str) -> OpaqueId {
    OpaqueId::new(id.to_owned())
}

pub fn time(at: i128) -> Value {
    Value::Time(Time(Int::from_i128(at)))
}

/// The same request, with this header as well.
pub fn with_header(mut request: ApiRequest, header: &str, value: &str) -> ApiRequest {
    request.headers.push((header.to_owned(), value.to_owned()));
    request
}

/// The same request, under the key this one holds.
pub fn with_key(request: &ApiRequest, keyed: &ApiRequest) -> ApiRequest {
    ApiRequest {
        headers: keyed.headers.clone(),
        ..request.clone()
    }
}
