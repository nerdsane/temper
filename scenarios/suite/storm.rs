//! The storm runner, after temperd's own DST storms (vendor/temperd/crates/dst/src/scenarios/swarm.rs). A seed draws
//! its run: how many nodes, which apps are loaded, the mix of steps and how many there are. The storm runs in temperd's
//! order (decision 207). First its setup, with every one of the seed's faults held, the outside world's seeded failures
//! among them, asks the whole install path through the nodes' fronts, as an operator does: the platform making a tenant
//! or binding its issuer, a person making an app or proposing its bundle, and the platform reading the status of an app
//! whose deploy went through until it says the app is adopted, each read held until the status changes. Each request is
//! asked at most `SETUP_ASKS_EACH` times, and a setup that does not install all of it fails the seed as a setup that
//! failed. Then the faults begin (`Sim::begin_faults`), and each of the storm's own steps is one draw under them: a
//! caller's request through the one client (crates/temper-scenarios/src/client.rs) at a node's front, a grant given or
//! taken, a read, or a step of the seed's own schedule, which draws the faults of the simulator's fault model by its
//! weights. The setup has installed everything by then, so the storm's install and deploy kinds find nothing of the
//! path left to send, and each takes a step of the seed's schedule instead. The install path asked under the seed's
//! faults is the installs storm's (`INSTALLS`), which has no setup before them: its start's own pass at the path and
//! its install and deploy steps are under the faults from the run's first step, and its quiet phase holds that what
//! they left goes through once they stop. Every written schedule sets up before its faults
//! (`Run::start_set_up_before_the_faults`), as the lists unit's scenarios do. A seed also draws how many of its
//! callers' requests are in flight at once at most (`FLYING`): with one, a request step's request is answered before the next step, as a caller
//! who waits for each answer asks; with more, a request step begins its request and the storm goes on, every request in
//! flight at the nodes' fronts going on with each transition the run takes (front.rs), until as many are in flight as
//! the seed drew, and what is still in flight at the storm's end goes on to its end before anything looks at what the
//! storm left. Every invariant (`invariant::every`) is checked after every transition of the run, whatever took it.
use core::net::{IpAddr, Ipv4Addr};
use std::collections::{BTreeMap, BTreeSet};

use temper_check::loader_checks::sheet_reads::{StatusAfter, starting_status, status_writes};
use temper_ir::kinds::App;
use temper_ir::kinds::action::Sources;
use temper_ir::limits::Caps;
use temper_ir::values::Name;
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::commit::{CommitKey, CommitRecord, MoveReply, RefusedFor};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::platform::PlatformMachine;
use temper_sim::outside::{Answer, Outside, Turn};
use temper_sim::{
    ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, BundleStore, Event, Failure, Focus, HeldPass, ModulesStore, Options,
    OutsideWork, Request, Scenario, Schedule, Sim, Step, VaultAt, WIDEST_SKEW_MS, World,
};

use super::apps::{self, Loaded, Place};
use super::caller::{Claims, Issuer};
use super::front::{self, Book, Front};
use super::grants_wait::Watch;
use super::invariant::{self, Heard, HeardLog, Invariant, NothingAsked, Observed, RunStarted, Snapshot};
use crate::Ending;
use crate::client::{Asked, Asks, To};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, Conditional, MoveRequest};
use temper_kernel::outcome::{WriteOutcome, write_outcome};
use temper_kernel::served::table_of_stored;
use temper_kernel::start::{ConfiguredIssuer, OperatorConfig};

/// How many nodes a seed's cluster has, each as likely: a storm draw.
const NODES: [u64; 3] = [3, 4, 5];
/// How many steps a storm draws, each as likely: a storm draw. A storm's setup, before its faults, asks the whole
/// install path (`SETUP_ASKS_EACH`).
const STEPS: [usize; 3] = [40, 80, 160];
/// How many times, at most, the storm's setup before its faults (decision 207) lets any one request of the install path
/// be asked in all, counted on the request (`Pending::asks`): once, the start's own pass (`found`) or the setup's for one
/// queued after that pass. With the simulator's faults held, the outside world's seeded failures among them, a request
/// of the install path that does not go through on its first ask is a defect, not a draw, and the setup fails the seed,
/// naming it. An adoption's read is a plain read of the status as it is and then, if no node has adopted the deploy
/// yet, a wait on the status's change (`?after=`, S-WORK-04): the plain read, answered, is no ask that failed, and the
/// wait is its one ask (`Run::install`). From decision 207's landing this was 2, which let any request a second ask:
/// at main 422462e97, of storm seeds 0-63, only seed 33 asked any request twice, four adoption reads whose plain read
/// came before any node adopted the app and whose wait said adopted (traced: RED.md, "A plain status read before the
/// adoption"); at fd400c4c6 seed 9's two were the same (DST-FINDINGS 230).
const SETUP_ASKS_EACH: usize = 1;
/// One move but a make in this many, on a record whose status the client heard, is drawn among the storm's moves its
/// app's IR lets that status take, so an app's later statuses, its timed ones among them, are reached; the rest are
/// drawn as before, and a move its record's status refuses is still asked on purpose: a storm draw.
const BY_STATUS_ONE_IN: usize = 2;
/// The storm's moves, each at the number its draw gives it: the record type and the action each asks, which
/// `Run::a_request` builds each move of. What a status lets a move take is the app's IR's (`Action::sources`).
const STORM_MOVES: [(&str, &str); 19] = [
    (COUNTER_SET, "start"),
    (COUNTER_SET, "bump"),
    (COUNTER_SET, "stop"),
    (DESK_SET, "open_desk"),
    (RUNNER_SET, "send_run"),
    (PAGE_SET, "ask"),
    (PAGE_SET, "ask_again"),
    (WAIT_SET, "open"),
    (WAIT_SET, "poke"),
    (WAIT_SET, "settle"),
    (WAIT_SET, "reopen"),
    (WAIT_SET, "close"),
    (JOB_SET, "ask"),
    (TELL_SET, "tell"),
    (TELL_SET, "tell_again"),
    (ENTRY_SET, "open_entry"),
    (ENTRY_SET, "amend"),
    (ENTRY_SET, "post"),
    (ENTRY_SET, "settle"),
];
/// How many records of each app a storm's callers ask of, each as likely: a storm draw.
const RECORDS: [usize; 3] = [2, 4, 8];
/// How many tenants the platform makes in a seed's cluster, each with one counter and one relay: a storm draw.
const TENANTS: [usize; 2] = [2, 3];
/// How many of the storm's own requests a seed's callers have in flight at the nodes' fronts at most, each as likely: a
/// storm draw, from a stream of its own. One is a caller who waits for each answer before asking again, as the storm
/// asked before its front held more than one; more is that many callers asking at once, from any node, each a request
/// in flight there (`Front::begin_tries`).
const FLYING: [usize; 4] = [1, 2, 4, 8];
/// One caller in this many is not a person (an agent acting for one, or no one), whom the apps' policies may refuse, and
/// one relay in this many names a desk of another tenant's: a storm draw.
const ONE_IN: usize = 4;
/// How many people each tenant has, each as likely: its app's maker, person 0, and those it lets in: a storm draw.
const PEOPLE: [usize; 2] = [2, 3];
/// One grant step in this many asks for a role, which no app of the storm's declares, so it is refused as no grant its
/// bundle can give; the rest an approver, which a bundle need not declare, or, on the ledger, the clerk role its bundle
/// declares: a storm draw.
const ROLE_ONE_IN: usize = 4;
/// One post of the ledger's in this many is asked by a person the client last heard given or taken the clerk role on
/// that ledger, if it heard one, from a stream of its own, so a grant's change meets the move it changes; the rest by
/// whoever the storm's people draw gives: a storm draw.
const BY_A_CLERK_ONE_IN: usize = 2;
/// One give or take of a ledger's clerk role in this many that the client heard committed is followed, in the same
/// step, by time passing past the grants' window and then a post by that person on one of the ledger's entries the
/// client heard made (`Run::a_clerks_post`), so a node that adopted the ledger's grants before the change decides that
/// post after it, outside the window of its answer from before (S-POLICY-04, decisions 178 and 210): a storm draw.
const CLERK_POSTS_ONE_IN: usize = 2;
/// One takeover in this many of a counter's record, as its owner record shows it after a step of a storm that steps a
/// new holder's clock back (`Storm::steps_a_new_holder_back`), is followed, in the same step, by S-COMMIT-01's race at
/// the new holder (`Run::a_new_holders_clock_steps_back`), from a stream of its own, so no other draw moves: a storm
/// draw.
const STEPPED_BACK_ONE_IN: usize = 2;
/// How long time passes before such a post, each as likely: past decision 178's 10 s window, so a node's answer asked
/// before the change is out of it when the post is decided, the seed's faults drawn meanwhile (`Sim::pass`).
const CLERK_WAIT_MS: [u64; 2] = [15_000, 35_000];
/// The role a grant step asks for, which no app of the storm's declares: a name, not a bound.
const UNDECLARED_ROLE: &str = "reader";

/// The record types the storm's moves name.
const COUNTER_SET: &str = "Counter";
const DESK_SET: &str = "Desk";
const RUNNER_SET: &str = "Runner";
/// The pager's record type.
const PAGE_SET: &str = "Page";

/// Leases each wait on a run may take, as temperd's own quiet phase allows ("each within 12 leases plus twice the widest
/// skew", vendor/temperd/crates/dst/src/scenarios/quiet.rs).
const LEASES_TO_SETTLE: u64 = 12;

/// How long on the run's clock any wait on it may take: twelve of the run's leases and twice the widest skew a node's
/// clock is set off by (`WIDEST_SKEW_MS`), as temperd's quiet phase allows, and one ask's whole wait, as a node promises
/// its caller (`ASK_WITHIN_MS` and `ASK_HEAR_ITS_END_MS`, the simulator's statement of `Node::ask`'s limits). The quiet
/// phase bounds each of its waits by it, the end of the faults (`Sim::quiet`) among them, and a scenario that holds a
/// cut until something happens bounds the cut by it, so neither is a drawn time.
pub fn wait_bound_ms(run: &Run) -> u64 {
    wait_bound_of(&run.sim)
}

/// The same bound, read of the run's simulator alone, for the fronts (front.rs), which hold no `Run`.
pub fn wait_bound_of(sim: &Sim<PlatformMachine>) -> u64 {
    LEASES_TO_SETTLE * sim.lease_ms() + 2 * WIDEST_SKEW_MS + ASK_WITHIN_MS + ASK_HEAR_ITS_END_MS
}
/// Where the pager's one destination answers, in the run's one outside world: keeper.declared.example, as pager.qnt
/// declares it.
const KEEPER: (&str, [u8; 4]) = ("keeper.declared.example", [93, 184, 216, 60]);
/// The waits' record type.
const WAIT_SET: &str = "Wait";
/// The keyed app's record type.
const JOB_SET: &str = "Job";

/// A job's ask: the two paths its module calls, under the keyed destination's prefix, each the job's own.
fn job_ask(job: &str) -> Vec<(String, temper_ir::values::Value)> {
    vec![
        ("first_path".to_owned(), apps::text(&format!("first/{job}"))),
        ("second_path".to_owned(), apps::text(&format!("second/{job}"))),
    ]
}
/// Where the keyed app's one destination answers, in the run's one outside world: api.keyed.example, as keyed.qnt
/// declares it.
const KEYED_DESTINATION: (&str, [u8; 4]) = (super::inv_keys::KEYED_HOST, [93, 184, 216, 61]);
/// The teller's record type.
const TELL_SET: &str = "Tell";
/// The ledger's record type (apps/ledger.qnt), whose post takes the role `CLERK`, which a grant gives.
const ENTRY_SET: &str = "Entry";
/// The role the ledger declares, which its policy lets post an entry (apps/ledger.qnt's `roles`): a name.
const CLERK: &str = "clerk";
/// The teller's five destinations, where each answers in the run's one outside world, as teller.qnt declares them:
/// names, not bounds. Each tell asks one effect of `brief`, which keeps keys for ten seconds, then one of `queried`,
/// which honours keys and has a status query, `once`, which is at most once, and `bare`, which honours no keys, then
/// one more of `brief`, and last one of `hop`, whose target redirects it to another host (teller.qnt).
const TELLER_DESTINATIONS: [(&str, [u8; 4]); 5] = [
    ("queried.teller.example", [93, 184, 216, 70]),
    ("once.teller.example", [93, 184, 216, 71]),
    ("bare.teller.example", [93, 184, 216, 72]),
    ("brief.teller.example", [93, 184, 216, 73]),
    ("hop.teller.example", [93, 184, 216, 74]),
];
/// A host no app declares, which the outside world names so that a connection there can be made, and where `hop`'s
/// target redirects each tell: written as SPEC's S-DOOR-08 writes it, so that a request handler reading the host after the `@` as
/// the destination's would send the hop there. The request handler must refuse that hop, as another host than `hop` fixes.
const TELL_ELSEWHERE: (&str, [u8; 4]) = ("elsewhere.example", [93, 184, 216, 75]);
/// Where `hop`'s target redirects a tell: `TELL_ELSEWHERE`'s host, with `hop`'s own host written before an `@`.
const TELL_HOP_LOCATION: &str = "https://elsewhere.example/@hop.teller.example/v1/tell";
/// Where each teller destination's status query answers, below its prefix, as teller.qnt declares it.
const TELL_STATUS: &str = "/v1/status";

/// What each of a tell's own targets does with its attempts, by its destination's place in `TELLER_DESTINATIONS`, so
/// that every tell reaches what each destination declares: at `queried` and at `bare` the first attempt's connection
/// breaks once the far side has read it, so its end is unknown, and then the target answers, so `queried` puts the unknown
/// to its status query first and `bare`, with no query, sends it again; at `once` the first attempt is answered 503, a
/// typed transient that says nothing was performed, which ends an at-most-once effect failed; and at `brief` every attempt
/// is answered 503, so its resends run out at what its target keeps keys for; at `hop` every attempt is answered with a
/// redirect to `TELL_HOP_LOCATION`. Each tell is a record of its own, so a target is that tell's alone; the seed's own
/// faults come on top.
fn tell_turns(destination: usize) -> Vec<Turn> {
    let (answered, busy) = (
        Turn::Answer(Answer::plain(200, "ok")),
        Turn::Answer(Answer::plain(503, "")),
    );
    match destination {
        0 | 2 => vec![Turn::Break, answered],
        1 => vec![busy, answered],
        4 => vec![Turn::Answer(Answer::redirect(302, TELL_HOP_LOCATION))],
        _ => vec![busy],
    }
}

/// The kinds of step a storm draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A caller's request, by the one client, at a node's request handler.
    Request,
    /// One step of the seed's own schedule, the faults it draws among them.
    Schedule,
    /// The next request of the install path, but a bundle's, that has not yet gone through: the platform making a
    /// tenant or binding its issuer, or a person making an app. With none left it is a step of the seed's schedule.
    Install,
    /// The next proposal of a made app's bundle that has not yet gone through, or read of the status of one that has
    /// until it is adopted. With none left it is a step of the
    /// seed's schedule.
    Deploy,
    /// The platform gives a grant on an installed app to one of its tenant's people, or takes one (`Run::a_grant`).
    Grant,
    /// A person reads one of its tenant's installed apps through a node's front, by production's GET routes
    /// (`Run::a_read`).
    Read,
    /// A caller asks again, under its key, a move the client finished, with the same request or another body under that
    /// key (`Run::a_key_again`): S-COMMIT-03's repeat, and a write under another write's key.
    KeyAgain,
    /// A person makes a new record: the counter's first move on an id none of the storm's records has had, under the
    /// faults (`Run::a_make`), so a seed never runs out of live records and makes are part of the workload (S-COMMIT-04).
    Make,
    /// Time passes on the run's clock for a drawn number of ms, the seed's faults drawn meanwhile (`Sim::pass`), so the
    /// storm's timers come due under them (`Run::time_passes`): temperd's Timer, Advance and MinuteJump steps.
    Time,
}

/// How often a storm draws each kind, out of 11,500, before its seed scales the mix: a storm draw.
const KINDS: [(Kind, u32); 5] = [
    (Kind::Request, 2_000),
    (Kind::Schedule, 8_000),
    (Kind::Install, 500),
    (Kind::Deploy, 500),
    (Kind::Grant, 500),
];
/// What a seed multiplies a kind's weight by, each as likely: a storm draw.
const SCALES: [u32; 3] = [1, 2, 4];
/// How often a storm draws a read, on `KINDS`' scale, before its seed scales it by one of `SCALES` drawn from a stream
/// of its own, so no draw of the mix before it moves: a storm draw.
const READS: u32 = 2_000;
/// The read routes a read step asks, each as likely: a record, its history, its commits, and a list of its type. An
/// app's status is not among them until the suite's front reads its simulated node's reports (front.rs's
/// `reports`, which answers none today), so that a status read is answered by the node and not by the front.
const READ_ROUTES: usize = 4;

/// One storm of the suite, as data (decision 208: a few storms, each over a couple of the suite's apps and its own
/// invariants, as temperd's own storms are each their own, vendor/temperd/crates/dst/src/scenarios/swarm.rs): the apps
/// each of its tenants installs, how often it draws each kind of step before its seed scales the mix, and the
/// invariants it holds every step of its run to. Every storm runs on the same `Run`, through the same front, setup and
/// quiet phase.
pub struct Storm {
    /// The apps each of its tenants installs, by their readable names in `APP_NAMES`.
    apps: &'static [&'static str],
    /// How many tenants its platform makes, and how many records of each app its callers ask of, each as likely: its
    /// seed draws one of each.
    tenants: &'static [usize],
    records: &'static [usize],
    /// How often it draws each kind of step but a read, and a read, on one scale, before its seed scales them.
    kinds: &'static [(Kind, u32)],
    reads: u32,
    /// What faults it leans on (`Options::weighted_for_a_storm`).
    focus: Focus,
    /// The invariants it holds every step of its run to, and the end look.
    judges: fn() -> Vec<Box<dyn Invariant>>,
    /// How many steps it draws, each as likely: its seed draws one.
    steps: &'static [usize],
    /// Whether its quiet phase asks again, as temperd's storms' quiet phase has each actor take a write (decision 208), by
    /// its request and under its key, every storm move whose caller the front told nothing (a 503, or no answer), its
    /// shell's asks of its record or not (`Run::open`), and the audit's floor, that its look holds a receipt, is held
    /// after the quiet phase. Every storm does (task t-v2-dst-liveness, Sesh and Rita, hub chat, 21 November 2026:
    /// safety is judged under the faults, liveness after them, within the quiet phase's bound). No storm holds the floor
    /// under its faults: SPEC promises progress once a cluster heals, not under any mix of faults, and a floor held there
    /// failed seeds before their quiet phase could say whether the cluster recovered. A written schedule's run
    /// (`A_WRITTEN_SCHEDULE`) asks nothing again and holds no floor: it judges its race.
    asks_again_in_the_quiet: bool,
    /// Whether a takeover of one of its counter's records is now and then followed by S-COMMIT-01's race at the new
    /// holder, in the written schedule's order (schedules.rs `taken_over_then_stepped_back`): a commit there, its wall
    /// clock stepped back, and another commit there (`STEPPED_BACK_ONE_IN`, `Run::a_new_holders_clock_steps_back`).
    steps_a_new_holder_back: bool,
    /// Whether its install path is its subject, asked under the seed's faults from the run's first step (`INSTALLS`):
    /// it has no setup before its faults, its start's own pass at the install path (`found`) and its install and deploy
    /// steps are under them, and the quiet phase holds what of the path the faults left to go through once they stop.
    /// Every other storm, and every written schedule, sets up before its faults (decision 207).
    sets_up_under_its_faults: bool,
    /// Whether a caller's move is drawn as an app first, each installed app as likely, then a move of that app, rather
    /// than as one of all its apps' moves, each as likely. An app with one move is then drawn as often as an app with
    /// five: a storm whose subject is one small app asks it as often as the rest. The outside-work storm does, so its
    /// keyed app's one move (a job) is a third of its callers' asks, not a fifth: with each call signed at send time,
    /// the key's judge under faults met fewer jobs than its floor asks over the seed set (checks/62-storm-reach, 4 of
    /// 64 against 5, 26 Nov), and more steps fell outside the faults. Every other storm keeps the flat draw, so their
    /// seeds draw what they drew.
    draws_an_app_first: bool,
    /// The profile of limits its nodes run under (`Scenario::caps`): production's, or the small-cap profile, whose sizes
    /// and counts a short run crosses (t-v2-dst-small-caps).
    profile: Caps,
}

/// The storm of every app of the suite and every invariant (`a_storm_holds_every_invariant`), and the storm the written
/// schedules start as.
pub const EVERY_INVARIANT: Storm = Storm {
    apps: &APP_NAMES,
    tenants: &TENANTS,
    records: &RECORDS,
    kinds: &KINDS,
    reads: READS,
    focus: Focus::NONE,
    judges: invariant::every,
    steps: &STEPS,
    asks_again_in_the_quiet: true,
    steps_a_new_holder_back: false,
    sets_up_under_its_faults: false,
    draws_an_app_first: false,
    profile: Caps::Production,
};

/// The storm a written schedule's run is shaped by: the storm of every invariant's apps, tenants, records, step mix and
/// faults, its judges every invariant, and no ask again in its quiet phase, so the audit holds no floor of a schedule's
/// run: a schedule judges its race, and its run's end holds what its own steps heard.
pub const A_WRITTEN_SCHEDULE: Storm = Storm {
    asks_again_in_the_quiet: false,
    ..EVERY_INVARIANT
};

/// A written schedule's run under the small-cap profile (`Caps::Small`): every size and count its nodes read under it is
/// `SMALL_CAPS_DIVISOR` times smaller, so a short schedule's workload crosses each cap (t-v2-dst-small-caps).
pub const A_WRITTEN_SCHEDULE_UNDER_SMALL_CAPS: Storm = Storm {
    profile: Caps::Small,
    ..A_WRITTEN_SCHEDULE
};

/// The commits and logs storm (decision 208, the design's storm 1: run/audit-13-nov/H-temperd-way-design.md in the
/// records): one tenant's counter and waits, a few records of each (the waits, whose moves all take no input, so a key
/// asked again with another action carries the same params, which S-COMMIT-03 tells from a repeat by its action alone),
/// its callers' moves and reads at the nodes' fronts and the seed's own schedule, leaning on what moves an actor and
/// its log (crashes, torn writes and lost syncs, stalls, takeovers, the store's losses, the disk, clock skew and a slow
/// store), and drawing disk corruption with the disk's faults (decision 209). One takeover of a counter's record in two
/// is followed by S-COMMIT-01's race at its new holder: a commit there, its clock stepped back, and another commit
/// (`STEPPED_BACK_ONE_IN`). Every invariant judges it; it is the home of those of one commit and one log.
pub const COMMITS_AND_LOGS: Storm = Storm {
    apps: &["counter", "waits"],
    tenants: &COMMITS_TENANTS,
    records: &COMMITS_RECORDS,
    kinds: &COMMITS_KINDS,
    reads: COMMITS_READS,
    focus: Focus {
        families: COMMITS_FAMILIES,
        corrupts_disks: true,
        fails_listings: false,
        slows_destinations: false,
    },
    judges: invariant::every,
    steps: &COMMITS_STEPS,
    asks_again_in_the_quiet: true,
    steps_a_new_holder_back: true,
    sets_up_under_its_faults: false,
    draws_an_app_first: false,
    profile: Caps::Production,
};
/// The follow-ons storm (decision 208, the design's storm 2: run/audit-13-nov/H-temperd-way-design.md in the records):
/// one tenant's relay and waits, a few records of each, its callers' moves at the nodes' fronts, time passing so the
/// waits' status timer comes due (`Kind::Time`), and the seed's own schedule, leaning on what moves a message and a
/// timer's fire (the network, stalls, takeovers, clock skew and a store's conflict on timer entries). Every invariant
/// judges it; it is the home of those of armings, fires and messages.
pub const FOLLOW_ONS: Storm = Storm {
    apps: &["relay", "waits"],
    tenants: &FOLLOW_ONS_TENANTS,
    records: &FOLLOW_ONS_RECORDS,
    kinds: &FOLLOW_ONS_KINDS,
    reads: FOLLOW_ONS_READS,
    focus: Focus {
        families: FOLLOW_ONS_FAMILIES,
        corrupts_disks: false,
        fails_listings: false,
        slows_destinations: false,
    },
    judges: invariant::every,
    steps: &FOLLOW_ONS_STEPS,
    asks_again_in_the_quiet: true,
    steps_a_new_holder_back: false,
    sets_up_under_its_faults: false,
    draws_an_app_first: false,
    profile: Caps::Production,
};
/// The tenants and sign-in storm (decision 208, the design's storm 4: run/audit-13-nov/H-temperd-way-design.md in the
/// records): in each of two or three tenants, with two or three people each, the relay, whose runners now and then
/// name another tenant's desk, and the ledger (apps/ledger.qnt), whose policy turns on the clerk role a grant gives
/// and on an entry's state, and whose post arms a settle that fires as the person who posted it. Its callers' moves at
/// the nodes' fronts, those who ask across what they may (callers_across.rs), the platform giving and taking grants
/// (the clerk role and approvers on the ledger, approvers on the relay, and now and then a role no app declares),
/// reads, time passing so a posted entry settles under the faults, and the seed's own schedule, leaning on what moves
/// a grant's or a tenant log's answer to a node and that answer's window (the network, a takeover and clock skew).
/// Every invariant judges it; it is the home of those of grants, policies, tenants and callers, and the one storm
/// whose apps' decisions turn on a grant, so that `grants_reach_in_time` can fail.
pub const TENANTS_AND_SIGN_IN: Storm = Storm {
    apps: &["relay", LEDGER_NAME],
    tenants: &TENANTS,
    records: &TENANTS_RECORDS,
    kinds: &TENANTS_KINDS,
    reads: TENANTS_READS,
    focus: Focus {
        families: TENANTS_FAMILIES,
        corrupts_disks: false,
        fails_listings: false,
        slows_destinations: false,
    },
    judges: invariant::tenants_judges,
    steps: &TENANTS_STEPS,
    asks_again_in_the_quiet: true,
    steps_a_new_holder_back: false,
    sets_up_under_its_faults: false,
    draws_an_app_first: false,
    profile: Caps::Production,
};
/// How many steps the tenants storm draws: the commits storm's 160 (its reach floors are held over the seed set,
/// checks/62-storm-reach).
const TENANTS_STEPS: [usize; 1] = [160];
/// How many records of each app its callers ask of, each as likely: few, so a grant's change meets moves of the same
/// entries, and an entry is posted, amended and settled more than once.
const TENANTS_RECORDS: [usize; 2] = [2, 4];
/// How often the tenants storm draws each kind of step but a read, on `KINDS`' scale: its callers' moves and the seed's
/// own schedule as the storm of every invariant draws them, the platform's grants four times as often as there and as
/// often as a move, since they are its subject, and time passing, so a posted entry's settle comes due under the faults.
const TENANTS_KINDS: [(Kind, u32); 4] = [
    (Kind::Request, 2_000),
    (Kind::Schedule, 8_000),
    (Kind::Grant, 2_000),
    (Kind::Time, 1_000),
];
/// How often it draws a read, on the same scale: the storm of every invariant's.
const TENANTS_READS: u32 = 2_000;
/// The factor of each family of faults for the tenants storm, by `Focus`'s places: a takeover, the network and clock
/// skew 2 (what delays a grant's or a tenant log's answer, moves its holder, or moves a node's clock against its
/// window), every other family 1, none 0.
const TENANTS_FAMILIES: [u32; 12] = [1, 1, 1, 2, 2, 1, 1, 1, 2, 1, 1, 1];
/// The outside-work storm (decision 208, the design's storm 3: run/audit-13-nov/H-temperd-way-design.md in the
/// records): one tenant's teller, whose moves each ask plain outside effects of five declared destinations, each
/// scripted by `tell_turns`, its pager, whose move asks a calling module's run of a destination that honours no keys,
/// and its keyed app, whose module calls its destination twice naming no key, each call signed at send time with the
/// destination's key by the signing module the destination names;
/// a few records of each, its callers' moves and reads at the nodes' fronts, and the seed's own schedule, leaning on
/// what an outside call meets: crashes in and between a commit's writes, a takeover, the network, the store's losses
/// and a slow store. Every invariant judges it; it is the home of those of effects, module calls and keys.
pub const OUTSIDE_WORK: Storm = Storm {
    apps: &["pager", "keyed", "teller"],
    tenants: &OUTSIDE_TENANTS,
    records: &OUTSIDE_RECORDS,
    kinds: &OUTSIDE_KINDS,
    reads: OUTSIDE_READS,
    focus: Focus {
        families: OUTSIDE_FAMILIES,
        corrupts_disks: false,
        fails_listings: false,
        slows_destinations: true,
    },
    judges: invariant::every,
    steps: &OUTSIDE_STEPS,
    asks_again_in_the_quiet: true,
    steps_a_new_holder_back: false,
    sets_up_under_its_faults: false,
    draws_an_app_first: true,
    profile: Caps::Production,
};
/// The installs storm (the design's landing 7e; decision 207 put the install path asked under faults here, once every
/// written schedule sets up before its faults): its subject is the install path itself, the platform making each
/// tenant and binding its issuer, a person making the counter and the waits and proposing their bundles, and the
/// platform's read of each deployed app's status until a node adopts it, each request through a node's front under
/// its key, asked under the seed's faults from the run's first step, the start's own pass among them
/// (`sets_up_under_its_faults`). Its install and deploy steps draw what of the path a fault kept back again, as often
/// as its callers' moves and the seed's schedule together, and its callers ask moves of what went through. Every
/// invariant judges every step; its quiet phase holds that each request of the path the faults left goes through once
/// they stop, each within the quiet bound, and the audit's floor after it.
pub const INSTALLS: Storm = Storm {
    apps: &["counter", "waits"],
    tenants: &TENANTS,
    records: &COMMITS_RECORDS,
    kinds: &INSTALLS_KINDS,
    reads: READS,
    focus: Focus::NONE,
    judges: invariant::every,
    steps: &INSTALLS_STEPS,
    asks_again_in_the_quiet: true,
    steps_a_new_holder_back: false,
    sets_up_under_its_faults: true,
    draws_an_app_first: false,
    profile: Caps::Production,
};
/// The record of each tenant's counter a storm's quiet phase makes (`Run::ask_each_counter_a_write`): a name no caller
/// of the storm names (theirs are `r<n>`), not a bound.
const QUIET_RECORD: &str = "quiet";
/// How many steps the installs storm draws: the focused storms' 160.
const INSTALLS_STEPS: [usize; 1] = [160];
/// How often the installs storm draws each kind of step but a read, on `KINDS`' scale: its callers' moves and the
/// seed's own schedule as the storm of every invariant draws them, and the install path's two kinds, its subject, at
/// 5,000 each, so that together they are drawn as often as the rest.
const INSTALLS_KINDS: [(Kind, u32); 4] = [
    (Kind::Request, 2_000),
    (Kind::Schedule, 8_000),
    (Kind::Install, 5_000),
    (Kind::Deploy, 5_000),
];
/// How many steps the outside-work storm draws: the commits storm's 160 (its reach floors are held over the seed set,
/// checks/62-storm-reach).
const OUTSIDE_STEPS: [usize; 1] = [160];
/// How many tenants the outside-work storm's platform makes: one, so its callers' moves land on few actors.
const OUTSIDE_TENANTS: [usize; 1] = [1];
/// How many records of each app its callers ask of, each as likely: few, so a page is asked again and a tell told
/// again while its effects are out.
const OUTSIDE_RECORDS: [usize; 2] = [2, 4];
/// How often the outside-work storm draws each kind of step but a read, on `KINDS`' scale: its callers' moves and the
/// seed's own schedule as the storm of every invariant draws them; its apps install before any fault, and none reads
/// a grant.
const OUTSIDE_KINDS: [(Kind, u32); 2] = [(Kind::Request, 2_000), (Kind::Schedule, 8_000)];
/// How often it draws a read, on the same scale: the storm of every invariant's.
const OUTSIDE_READS: u32 = 2_000;
/// The factor of each family of faults for the outside-work storm, by `Focus`'s places: crashes, a takeover, the
/// network, the store's losses and slowness 2 (what an outside call's journaled start, its attempt and its outcome
/// meet between them), every other family 1, none 0.
const OUTSIDE_FAMILIES: [u32; 12] = [2, 1, 1, 2, 2, 2, 1, 1, 1, 1, 2, 1];
/// How many steps the follow-ons storm draws, each as likely: the commits storm's 160 (its reach floors are held over
/// the seed set, checks/62-storm-reach).
const FOLLOW_ONS_STEPS: [usize; 1] = [160];
/// How many tenants the follow-ons storm's platform makes: one, so its runners' messages and its waits' fires land on
/// few actors.
const FOLLOW_ONS_TENANTS: [usize; 1] = [1];
/// How many records of each app its callers ask of, each as likely: few, so a desk's runners and a wait's moves land on
/// few records, and a wait is moved and fired on more than once.
const FOLLOW_ONS_RECORDS: [usize; 2] = [2, 4];
/// How often the follow-ons storm draws each kind of step but a read, on `KINDS`' scale: its callers' moves, the seed's
/// own schedule, and time passing (`Kind::Time`); its apps install before any fault, and neither reads a grant.
const FOLLOW_ONS_KINDS: [(Kind, u32); 3] = [(Kind::Request, 2_000), (Kind::Schedule, 8_000), (Kind::Time, 1_000)];
/// How often it draws a read, on the same scale: the storm of every invariant's.
const FOLLOW_ONS_READS: u32 = 2_000;
/// The factor of each family of faults for the follow-ons storm, by `Focus`'s places: stalls, a takeover, the network,
/// clock skew and a store's conflict 2, every other family 1, none 0.
const FOLLOW_ONS_FAMILIES: [u32; 12] = [1, 1, 2, 2, 2, 1, 1, 1, 2, 2, 1, 1];
/// How long a time step passes, each as likely: from a second to past the waits' 30 s lapse (apps/waits.qnt), so a
/// wait left waiting lapses under the faults.
const TIME_MS: [u64; 4] = [1_000, 5_000, 15_000, 35_000];
/// How many steps the commits storm draws: 160, the shortest that met its reach targets, the make step drawing new
/// records under its faults (run/logs/storm-reshape/ in the records, decision 208).
const COMMITS_STEPS: [usize; 1] = [160];
/// How many tenants the commits storm's platform makes: one, so its callers' moves land on few actors.
const COMMITS_TENANTS: [usize; 1] = [1];
/// How many records of each of its apps its callers ask of, each as likely: few, so races land on one record.
const COMMITS_RECORDS: [usize; 2] = [2, 4];
/// How often the commits storm draws each kind of step but a read, on `KINDS`' scale: its callers' moves, the seed's
/// own schedule, a move asked again under its key, and a new record's make; its apps install before any fault, and
/// neither reads a grant. The make is at 1,500, chosen by reach once the waits were beside the counter: with them, more
/// of a make's asks were answered 503 before they reached the kernel (630 of 933, 67.5%, against 569 of 985, 57.8%,
/// counter-only, finding 6's fix in; run/logs/storms/trace2-*.log), the extra ones nearly all the API's ask of the
/// tenant's platform log unanswered under the faults past decision 200's 10 s window (seeds 28-63: 257 such against
/// 191, run/logs/storms/trace3-*-28-63.log; why that ask goes unanswered more often, not traced), so at 1,000 makes
/// were told committed under the faults on 30 of 64 seeds, below their floor of 31
/// (run/logs/storms/reach-commits-storm-ee3f26ed4-64.txt in the records), and at 1,500 on 39
/// (reach-commits-storm-26069ecda-64.txt, 166 in all).
const COMMITS_KINDS: [(Kind, u32); 4] = [
    (Kind::Request, 2_000),
    (Kind::Schedule, 8_000),
    (Kind::KeyAgain, 1_000),
    (Kind::Make, 1_500),
];
/// How often it draws a read, on the same scale: as often as a move and more, for the reads' judges.
const COMMITS_READS: u32 = 4_000;
/// The factor of each family of faults for the commits storm, by `Focus`'s places: a takeover and clock skew 2, every
/// other family 1. Chosen by reach (decision 208): over seeds 0-38 of 0-63 at 40 to 160 steps, the factors that
/// had crashes, torn writes, stalls, the store's losses, the disk and slowness at 2 and a takeover and clock skew at 4
/// let 63 of 620 storm writes reach their record and 19 commit under the faults (a node reached its 228th process in
/// one run), where these let 244 of 730 reach it and 77 commit, the same as every family at 1 (273 of 771, 77), with
/// more takeovers (258 against 175) for the commit-path races (run/logs/storm-reshape/ in the records).
const COMMITS_FAMILIES: [u32; 12] = [1, 1, 1, 2, 1, 1, 1, 1, 2, 1, 1, 1];

impl Storm {
    /// Whether its tenants install this app, by its place among `APP_NAMES` (a written schedule's own app, past them, is
    /// the schedule's to install).
    fn installs(&self, app: usize) -> bool {
        APP_NAMES.get(app).is_none_or(|name| self.apps.contains(name))
    }

    /// How many of the suite's apps its tenants install, as the install path counts them (`installs`), and the ledger,
    /// each tenant's own past the suite's six and any of a written schedule's own (`Run::ledger_at`), when it lists it:
    /// a name it lists that is none of these, or one it lists twice, adds none.
    fn installed(&self) -> usize {
        let six = (0..APP_NAMES.len()).filter(|app| self.installs(*app)).count();
        six.saturating_add(usize::from(self.apps.contains(&LEDGER_NAME)))
    }
}

/// What one seed's storm turns on, from a stream of its own, so the same seed always gets the same run.
#[derive(Clone, Debug)]
pub struct Swarm {
    pub seed: u64,
    pub nodes: Vec<u64>,
    pub steps: usize,
    pub records: usize,
    /// How many tenants the platform makes, each with a counter and a relay.
    pub tenants: usize,
    /// How many of the storm's own requests its callers have in flight at once at most.
    pub flying: usize,
    /// How many people each tenant has, its apps' maker among them.
    pub people: usize,
    kinds: Vec<(Kind, u32)>,
}

/// One tenant's apps a storm's callers ask of, each by its place, as the kernel minted its ids: one a fault kept from
/// being made or installed is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tenant {
    pub counter: Option<Place>,
    pub relay: Option<Place>,
    pub pager: Option<Place>,
    pub waits: Option<Place>,
    pub keyed: Option<Place>,
    pub teller: Option<Place>,
    pub ledger: Option<Place>,
}

impl Swarm {
    /// This seed's run of this storm.
    #[must_use]
    pub fn of(seed: u64, shape: &Storm) -> Self {
        let mut draw = Schedule::stream(seed, "suite storm");
        let count = NODES[draw.choose(NODES.len())];
        let steps = shape.steps[draw.choose(shape.steps.len())];
        let records = shape.records[draw.choose(shape.records.len())];
        let tenants = shape.tenants[draw.choose(shape.tenants.len())];
        let mut kinds: Vec<(Kind, u32)> = shape
            .kinds
            .iter()
            .map(|(kind, weight)| (*kind, weight.saturating_mul(SCALES[draw.choose(SCALES.len())])))
            .collect();
        // Drawn still, though nothing reads it since every run sets up before its faults (task t-v2-dst-setup-first: it
        // was a written schedule's budget of install requests under them), so every draw after it, and each seed's trace,
        // stays as it was.
        let _setup = draw.choose(STEPS.len());
        // Drawn last, so no draw before it moves.
        let people = PEOPLE[draw.choose(PEOPLE.len())];
        // A stream of its own, so every draw before it is as it was.
        let flying = FLYING[Schedule::stream(seed, "suite storm flying").choose(FLYING.len())];
        // The reads' scale from a stream of its own as well.
        let scale = SCALES[Schedule::stream(seed, "suite storm reads mix").choose(SCALES.len())];
        kinds.push((Kind::Read, shape.reads.saturating_mul(scale)));
        Self {
            seed,
            nodes: (1..=count).collect(),
            steps,
            records,
            tenants,
            flying,
            people,
            kinds,
        }
    }

    /// The kind of the next step.
    fn kind(&self, draw: &mut Schedule) -> Kind {
        let total: u32 = self.kinds.iter().map(|(_, weight)| weight).sum();
        let mut at = u32::try_from(draw.choose(usize::try_from(total).unwrap_or(usize::MAX))).unwrap_or(0);
        for (kind, weight) in &self.kinds {
            if at < *weight {
                return *kind;
            }
            at = at.saturating_sub(*weight);
        }
        Kind::Schedule
    }
}

/// The scenario a storm's simulator runs: it asks nothing of its own, and after every transition it holds the run to
/// every invariant, by what an observer could see.
pub struct Judge {
    invariants: Vec<Box<dyn Invariant>>,
    /// Each ask the one client has finished, and how it ended, in the order their ends were heard: only ever added to.
    pub heard: HeardLog,
    /// Each ask the one client is making now, from the requests in flight at the nodes' fronts, in the order sent.
    pub asking: Vec<Heard>,
    /// The end heard of each of `asking` in the transition going on, by its id, with the moment it was heard, for the
    /// front to take once the transition is over (`settle`), as the one client hears an ask's end once the transition
    /// that brought it is over.
    ends: Vec<(u64, Event, usize)>,
    /// How many sends and ends the client has had, each its own moment.
    moments: usize,
    /// The node each ask in `asking` was sent from, by its id.
    sent_from: BTreeMap<u64, u64>,
    /// Each handler's run that began on a node, of an actor a caller asked of, in order, for the invariants.
    pub runs: Vec<RunStarted>,
    /// Each commit of a control actor its client heard answered, by that actor, at the transition it was heard, and its
    /// position, in order, for the invariants.
    pub control_commits: Vec<invariant::ControlCommit>,
    /// Which of `asking` each call the front sent went as, by the call's id (`sent_as`): an end is its call's.
    calls: BTreeMap<u64, u64>,
    /// The ask being sent now, until its call's id comes back.
    sending_now: Option<u64>,
    /// Each end heard while an ask was being sent, of a call whose id had not come back, by that id, with the moment it
    /// was heard: it is that ask's if the ask went as that call.
    heard_while_sending: Vec<(u64, Event, usize)>,
    /// Each actor a caller has asked of.
    pub actors: Vec<String>,
    /// Each app the storm loaded, by the hash of the bundle it is served under.
    pub apps: Vec<(String, App)>,
    /// Each app's control actor, by its runtime name, with the hash of the bundle its app was loaded under there.
    pub served: Vec<(String, String)>,
    /// Which of `heard` a node's shell asked, for a request at its front (front.rs): its caller asks again by sending its
    /// request again under its key, as the install path does (`Run::install_the_first`), not by the shell's ask.
    pub by_a_shell: Vec<usize>,
    /// Which of `heard` are a storm move's own asks whose caller the front told nothing (a 503, or no answer): the move
    /// is open to its caller whatever the shell heard of it, so the quiet phase asks it again under its key.
    pub told_nothing: Vec<usize>,
    /// Each write the key-again step sent as another write under a move's key (`Run::a_key_again`), as the kernel's form
    /// of it: the only writes, however often asked (its quiet phase's repeats among them), whose refusal as their key's
    /// conflict the audit holds to a commit of another action under their key by the bucket alone (audit.rs
    /// `another_writes`).
    pub other_writes: Vec<Vec<u8>>,
    /// Which calls' runs committed each row of each actor's log, from each commit its node's report said committed
    /// (`Event::Committed`), for the audit's rule on a refused or failed write (audit.rs `MadeBy`).
    pub made_by: super::audit::MadeBy,
    /// What the audit's look after the storm saw, under the faults (audit.rs `after_the_storm`): how many answers the
    /// client had heard, from which on the look after the quiet phase holds its floor, and how many receipts it held,
    /// said beside the quiet phase's at the run's end, one line per seed.
    pub under_faults: Option<super::audit::UnderFaults>,
    /// How the quiet phase's pass with nothing asking went, once it has run (quiet.rs `nothing_asking`), for
    /// `due_armings_end_with_nothing_asking`'s look at the run's end.
    pub nothing_asked: Option<NothingAsked>,
    /// Every event since a written schedule began to listen, in order, each with the transition it came at and the
    /// run's clock then: what an observer of the nodes' network and reports heard, for that schedule's own judging.
    /// `None` while none listens.
    pub listened: Option<Vec<(usize, u64, Event)>>,
    /// Each node whose runtime stopped itself, in order, with the transition it came at and why, for a schedule to say.
    pub stopped: Vec<(usize, u64, String)>,
    /// What the grants-wait schedule watches of one node after every transition, and holds to S-CLUSTER-03 once the
    /// faults are over (grants_wait.rs). `None` while none watches.
    pub watch: Option<Watch>,
    /// What each node heard in the transitions since the front last took them that may move a status, for the front to
    /// take once a transition is over (`settle`), as a held status wait hears it.
    moves: Vec<(u64, temper_api::StatusMoved)>,
    /// Each try at a node's front, as its caller sees it, and each ask whose end its shell has taken, with the shells'
    /// moment it was taken at (front.rs).
    pub tried: Vec<invariant::FrontTry>,
    pub taken: Vec<(u64, u64)>,
    /// What the invariants' looks while the run goes on have decoded of each node's log of each actor, so a look decodes
    /// again only the rows that are not as they were (`invariant::commits_of`).
    decoded: invariant::DecodedLogs,
    /// Each actor's app's control actor, read from its name once a run, for the invariants' looks while the run goes on.
    controls: invariant::Controls,
    /// Every request the outside world's services have read, as the last look found it: each look adds what they read
    /// since (`World::outside_heard_since`), which is all that is new, as what they have read only grows.
    outside: Vec<temper_sim::outside::Heard>,
    /// Each commit a node's report said committed since the last look, for the invariants to hear once (`Seen`).
    committed: Vec<invariant::Committed>,
    /// Each node's log of an actor an event since the last look changed or may have (`Seen::changed`).
    changed: BTreeSet<(u64, String)>,
    /// Each node's log of an actor whose restore began there (`Event::RestoreBegan`) and has not been heard to make its
    /// database ready (`Event::Restored`), while that node has a place for the actor: read at every look, as a restore
    /// puts its rows in the node's place for them at the step that installs them, which no event names, and the report
    /// that names it may never come (its node crashes, is lost or is fenced first).
    restoring: BTreeSet<(u64, String)>,
    /// The commit each node's database of each actor it has a place for stood at, as its writer counts them, at the
    /// last look: a log whose number moved since is changed, whatever moved it (a run of the kernel's own as much as a
    /// caller's), and is read again (`Seen::changed`).
    commits_at: BTreeMap<(u64, String), u64>,
    /// How many of `heard`, `tried` and `taken` the last look had.
    looked: (usize, usize, usize),
    /// Whether the audit's floor is held at the run's end, after the quiet phase, as a storm that asks again in its
    /// quiet phase holds it (`Storm::asks_again_in_the_quiet`), and not after the storm.
    floor_at_the_end: bool,
    /// The profile of limits the run's nodes run under (`Storm::profile`).
    profile: Caps,
}

impl Judge {
    /// The next of the client's moments: each send and each end is one, so that what was sent after an end is told
    /// apart from what was sent before it, which the transitions alone don't (an ask sent between two transitions and an
    /// end heard in the first carry one number).
    fn a_moment(&mut self) -> usize {
        self.moments = self.moments.saturating_add(1);
        self.moments
    }

    /// What an observer keeps of each run of an actor a caller asked of: when it began on its node's monotonic clock,
    /// and when it finished; each request a node's request handler answered itself, as a run that began and finished at once; and
    /// each commit of a control actor its client heard answered, with the transition it was heard at (inv_grants).
    fn ran(&mut self, event: &Event, world: &World<'_>) {
        let on = |node: u64| world.nodes().into_iter().find(|view| view.id() == node);
        let started = |this: &Self, (node, actor, body, epoch): (u64, &String, &Vec<u8>, Option<u64>), mono_ms| {
            let view = on(node)?;
            let control = invariant::control_of(actor);
            let held_its_control =
                control.is_some_and(|control| invariant::holding_on(world, &view).contains(&control));
            Some(RunStarted {
                node,
                life: view.boots(),
                mono_ms,
                transition: world.transition(),
                actor: actor.clone(),
                body: body.clone(),
                after: this.moments,
                epoch,
                ended: None,
                held_its_control,
            })
        };
        match event {
            Event::Started {
                node,
                actor,
                body,
                epoch,
            } if self.actors.contains(actor) => {
                let mono_ms = on(*node).and_then(|view| view.mono_ms());
                if let Some(run) =
                    mono_ms.and_then(|mono_ms| started(self, (*node, actor, body, Some(*epoch)), mono_ms))
                {
                    self.runs.push(run);
                }
            }
            // A run's end, where only one run of that actor under that epoch is open on that node: with two, which one
            // ended can't be told, so neither's span is cut short, and each is bounded by its move's answer.
            Event::Finished { node, actor, epoch, .. } => {
                let mono_ms = on(*node).and_then(|view| view.mono_ms());
                let open = |run: &&mut RunStarted| {
                    run.node == *node && run.actor == *actor && run.epoch == Some(*epoch) && run.ended.is_none()
                };
                let mut runs = self.runs.iter_mut().filter(open);
                if let (Some(run), None, Some(mono_ms)) = (runs.next(), runs.next(), mono_ms) {
                    run.ended = Some((mono_ms, world.transition()));
                }
            }
            Event::Answered {
                node,
                call,
                actor,
                body,
                reply,
            } => {
                let intercepted = world.intercepted_requests().iter().find(|one| one.call_id == *call);
                if let Some(intercepted) = intercepted.filter(|_| self.actors.contains(actor))
                    && let Some(mut run) = started(self, (*node, actor, body, None), intercepted.mono_ms)
                {
                    run.ended = Some((intercepted.mono_ms, intercepted.transition));
                    self.runs.push(run);
                }
                if let Ok(ControlReply::Committed { position }) = ControlReply::from_bytes(reply) {
                    self.control_commits.push((actor.clone(), world.transition(), position));
                }
            }
            _ => {}
        }
    }

    /// The front sends this ask now, from this node.
    pub fn sending(&mut self, mut heard: Heard, from: u64) {
        heard.sent_at = self.a_moment();
        self.sent_from.insert(heard.id, from);
        self.sending_now = Some(heard.id);
        self.asking.push(heard);
    }

    /// The ask being sent went as this call: the end of that call is its end, whenever it comes, and one heard while it
    /// was being sent is its end now.
    pub fn sent_as(&mut self, call: u64) {
        let heard = std::mem::take(&mut self.heard_while_sending);
        let Some(id) = self.sending_now.take() else {
            return;
        };
        self.calls.insert(call, id);
        for (one, event, at) in heard {
            if one == call {
                self.ended(id, event, at);
            }
        }
    }

    /// This is the end heard of this ask's call, at this moment, and when on its asking node's clock, if it was up. It
    /// goes among the ends of this transition by its moment, so the heard log keeps the order the ends were heard in,
    /// one held while its ask was being sent among them.
    fn ended(&mut self, id: u64, event: Event, at: usize) {
        let place = self.ends.partition_point(|(_, _, heard_at)| *heard_at < at);
        self.ends.insert(place, (id, event, at));
    }

    /// Whether this ask is still going on, its end not heard.
    #[must_use]
    pub fn is_asking(&self, id: u64) -> bool {
        self.asking.iter().any(|heard| heard.id == id) && !self.ends.iter().any(|(ended, ..)| *ended == id)
    }

    /// Each ask whose end the transitions so far brought is finished, in the order the ends were heard, and its shell
    /// told how it ended.
    pub fn settle(&mut self, book: &mut Book) {
        book.heard_by_nodes(std::mem::take(&mut self.moves));
        for (id, event, at) in std::mem::take(&mut self.ends) {
            let Some(place) = self.asking.iter().position(|heard| heard.id == id) else {
                continue;
            };
            let mut heard = self.asking.remove(place);
            self.sent_from.remove(&id);
            self.calls.retain(|_, ask| *ask != id);
            book.ended(id, front::ask_ended(Some(&event)));
            heard.ended = Some(event);
            heard.ended_at = Some(at);
            self.by_a_shell.push(self.heard.len());
            self.heard.push(heard);
        }
    }

    /// This ask's end was never heard, in all the time a node promises it: it is finished, with nothing heard.
    pub fn heard_no_end(&mut self, id: u64) {
        let Some(place) = self.asking.iter().position(|heard| heard.id == id) else {
            return;
        };
        let mut heard = self.asking.remove(place);
        self.sent_from.remove(&id);
        self.calls.retain(|_, ask| *ask != id);
        heard.ended_at = Some(self.a_moment());
        self.by_a_shell.push(self.heard.len());
        self.heard.push(heard);
    }
}

impl Scenario for Judge {
    fn caps(&self) -> Caps {
        self.profile
    }

    /// An end of an ask the client is making, by the call it went as (`sent_as`), as a client hears its own call's end on
    /// its own connection: several shells can ask one actor the same bytes at once (a control actor's grants, say), from
    /// one node or several, and each hears its own call's end. An end heard while its ask is being sent, before the
    /// call's id has come back, is that ask's once the id says so, in its place among the ends by when it was heard.
    /// The end of a call no ask in `asking` went as is no one's: a late end of an ask whose time ran out, or the end of
    /// an ask a node's outside work made, whose asker is a caller too (`Sim`'s outside turns).
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Some(moved) = front::moved_by(event) {
            self.moves.push(moved);
        }
        if let Some(listened) = self.listened.as_mut() {
            listened.push((world.transition(), world.elapsed_ms(), event.clone()));
        }
        if let Event::Stopped { node, reason } = event {
            self.stopped.push((world.transition(), *node, reason.clone()));
        }
        if let Some(watch) = self.watch.as_mut() {
            watch.heard(event, world.transition());
        }
        self.ran(event, world);
        // Each log an event changes or may change, for the next look's invariants to read from its node.
        if let Event::Committing { node, actor, .. }
        | Event::RolledBack { node, actor, .. }
        | Event::Committed { node, actor, .. }
        | Event::Restored { node, actor, .. } = event
        {
            self.changed.insert((*node, actor.clone()));
        }
        // A restore, from its start until its database is ready: its log is read at every look in between.
        match event {
            Event::RestoreBegan { node, actor, .. } => {
                self.restoring.insert((*node, actor.clone()));
            }
            Event::Restored { node, actor, .. } => {
                self.restoring.remove(&(*node, actor.clone()));
            }
            _ => {}
        }
        // A commit, kept with the life of its node it came in, for the next look's invariants to hear once.
        if let Event::Committed {
            node,
            actor,
            made,
            call,
        } = event
        {
            for (key, row) in made {
                self.made_by
                    .entry((actor.clone(), key.clone()))
                    .or_default()
                    .push((*call, row.clone()));
            }
            let nodes = world.nodes();
            let Some(life) = nodes
                .iter()
                .find(|view| view.id() == *node)
                .map(temper_sim::NodeView::boots)
            else {
                return Err(format!(
                    "a commit of {actor} on node {node} was reported while no node up is node {node}, so it is of no \
                     life an observer can name"
                ));
            };
            self.committed.push(invariant::Committed {
                node: *node,
                life,
                actor: actor.clone(),
                made: made.iter().map(|(key, _)| key.clone()).collect(),
            });
            return Ok(());
        }
        let (Event::Answered { call, .. } | Event::NotAnswered { call, .. }) = event else {
            return Ok(());
        };
        let known = self.calls.get(call).copied();
        let Some(id) = known.or(self.sending_now) else {
            return Ok(());
        };
        if !self.asking.iter().any(|heard| heard.id == id) {
            return Ok(());
        }
        let at = self.a_moment();
        match known {
            Some(_) => self.ended(id, event.clone(), at),
            None => self.heard_while_sending.push((*call, event.clone(), at)),
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        if let Some(watch) = self.watch.as_mut() {
            watch.look(world, &self.asking);
        }
        let more = world.outside_heard_since(self.outside.len());
        self.outside.extend(more);
        let seen = Observed::of(
            world,
            (&self.heard, &self.asking, (&self.runs, &self.control_commits)),
            &self.actors,
            (&self.apps, &self.served),
        )
        .trying(&self.tried, &self.taken)
        .decoding(&self.decoded)
        .naming(&self.controls)
        .hearing(&self.outside);
        let commits = std::mem::take(&mut self.committed);
        let mut changed = std::mem::take(&mut self.changed);
        // Each log whose database's commit number moved since the last look, or that a node newly has a place for; each
        // log whose restore is going on there; and each log of a node a fault changed the disk of where it lay
        // (`World::disk_damaged`), which no event names: every log such a node has a place for, at every look.
        let mut now = BTreeMap::new();
        let mut places = BTreeSet::new();
        for view in world.nodes() {
            let damaged = world.disk_damaged(view.id());
            for actor in view.actors() {
                if let Some(at) = view.commit_now(&actor) {
                    now.insert((view.id(), actor.clone()), at);
                }
                if damaged {
                    changed.insert((view.id(), actor.clone()));
                }
                places.insert((view.id(), actor));
            }
        }
        self.restoring.retain(|log| places.contains(log));
        changed.extend(self.restoring.iter().cloned());
        for (log, at) in &now {
            if self.commits_at.get(log) != Some(at) {
                changed.insert(log.clone());
            }
        }
        self.commits_at = now;
        let (heard_before, tried_before, taken_before) = self.looked;
        let new = invariant::Seen {
            commits: &commits,
            changed: &changed,
            heard_before,
            tried_before,
            taken_before,
        };
        for invariant in &self.invariants {
            let covers = invariant.covers().join(", ");
            invariant
                .saw(&new, &seen)
                .and_then(|()| invariant.check(&seen))
                .map_err(|broken| format!("{} ({covers}) broke: {}", broken.invariant, broken.what))?;
        }
        self.looked = (self.heard.len(), self.tried.len(), self.taken.len());
        Ok(())
    }
}

/// What a storm made through the front for one tenant: the tenant as its answer named it (which names its platform log
/// too), the issuer it binds to it that signs its people in, and each app made in it, by the storm's app it is and its
/// id.
#[derive(Clone, Debug)]
pub struct Made {
    pub tenant: String,
    pub issuer: Issuer,
    pub apps: Vec<(usize, String)>,
    /// The id its person goes by, as the front told them who they are (`POST /api/authorize`), once it has.
    pub person: Option<String>,
}

/// A request of the install path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Install {
    /// The platform makes a tenant.
    Tenant,
    /// The platform binds this made tenant's issuer to it.
    Issuer(usize),
    /// One of this made tenant's people makes this one of the storm's apps (`APP_NAMES`) in it.
    App(usize, usize),
    /// One of its people proposes the bundle of this one of its made apps, which the operator ran admission on first.
    Deploy(usize, usize),
    /// Its person asks the front who they are, about this one of its made apps, once its bundle is deployed.
    Whom(usize, usize),
    /// Its person writes their own per-user key of this one of its made apps, once they know who they are (S-DOOR-03,
    /// decision 192 (d) item 4): the value the request holds is sealed by the node's vault before it is answered.
    OwnKey(usize, usize),
    /// Its person writes a key of this one of its made apps that the app's policy does not let them write (S-DOOR-03,
    /// finding 183): the app's own key, scoped to no user. It is through once it is refused as the policy refuses it, and
    /// one that goes through ends the run.
    TheAppsKey(usize, usize),
    /// Its person writes the per-user key of a user other than themselves, which the app's policy does not let them
    /// write either (S-POLICY-09's built-ins, finding 183). Through as `TheAppsKey` is.
    AnothersKey(usize, usize),
    /// The platform writes this one of its made apps' own key, scoped to no user, once its bundle is deployed: the
    /// operator's control plane acting as the platform principal (S-DOOR-03), through the platform's route.
    AppKey(usize, usize),
    /// Its person writes the keyed app's own key, the one its destination hands its signing module (S-DOOR-03, S-DOOR-10):
    /// the value the keyed app's calls go out with, which inv_keys.rs knows.
    PersonsKey(usize),
    /// The platform reads the status of this made app whose deploy went through at this position of its control log,
    /// until it says the app is adopted through it (`adopted_through`, S-CLUSTER-07), as a caller who waits for its
    /// deploy to be served does: a deploy answers as its control log holds it, whether or not a node has adopted it
    /// (S-WORK-04).
    Adopted(usize, usize, u64),
}

impl Install {
    /// One request of each kind: a kind of its own is added here.
    fn every_kind() -> Vec<Self> {
        vec![
            Self::Tenant,
            Self::Issuer(0),
            Self::App(0, 0),
            Self::Deploy(0, 0),
            Self::Whom(0, 0),
            Self::OwnKey(0, 0),
            Self::TheAppsKey(0, 0),
            Self::AnothersKey(0, 0),
            Self::AppKey(0, 0),
            Self::PersonsKey(0),
            Self::Adopted(0, 0, 0),
        ]
    }

    /// Whether a tenant's install path holds one of this kind for each of its apps, or one in all.
    const fn of_an_app(self) -> bool {
        match self {
            Self::Tenant | Self::Issuer(_) | Self::PersonsKey(_) => false,
            Self::App(..)
            | Self::Deploy(..)
            | Self::Whom(..)
            | Self::OwnKey(..)
            | Self::TheAppsKey(..)
            | Self::AnothersKey(..)
            | Self::AppKey(..)
            | Self::Adopted(..) => true,
        }
    }
}

/// Who signs a request at the front: the issuer bound to a tenant, the audience its credentials are for and its subject,
/// and the program it was given to, for an agent acting for that subject.
#[derive(Clone, Debug)]
struct Signer {
    issuer: Issuer,
    audience: String,
    subject: String,
    program: Option<String>,
}

impl Signer {
    /// A credential it signs now, good for the issuer's credential life.
    fn signed(&self, now_ms: u64) -> String {
        let claims = Claims::of(&self.audience, &self.subject, now_ms);
        let claims = match &self.program {
            Some(program) => claims.by_program(program),
            None => claims,
        };
        self.issuer.signed(&claims)
    }
}

/// A request of the install path the storm has not yet heard go through, under the key it was first sent with, which
/// each later try of it carries, as an operator's does; for a status read, the version its last read answered,
/// which its next read waits to see change (`?after=`); and how many times it has been asked, the start's own pass
/// (`found`) among them, which the storm's setup before its faults holds to `SETUP_ASKS_EACH`.
#[derive(Clone, Debug)]
struct Pending {
    is: Install,
    key: String,
    after: Option<String>,
    asks: usize,
}

/// A commit an operator names, in lower-case hex, as long as git's: from a stream of its own, so every draw before it is
/// as it was.
fn a_kernel_commit(seed: u64) -> String {
    let mut draw = Schedule::stream(seed, "suite operator kernel commit");
    (0..40)
        .filter_map(|_| char::from_digit(u32::try_from(draw.choose(16)).unwrap_or(0), 16))
        .collect()
}

/// The audience a tenant's people's credentials are for.
pub const AUDIENCE: &str = "records";
/// The apps the storm makes in each tenant, by readable name.
const APP_NAMES: [&str; 6] = ["counter", "relay", "pager", "waits", "keyed", "teller"];
/// The ledger's readable name. It is not among `APP_NAMES`, whose places name the written schedules' own apps after
/// them: a storm that lists it installs it in each tenant at a place past those (`Run::ledger_at`), so no other storm's
/// or schedule's install path moves.
const LEDGER_NAME: &str = "ledger";
/// The pager, among `APP_NAMES`: each tenant's requests to make and deploy it go after the counter's, the relay's and
/// the waits', so the start's first pass at the install path tries those three first, as it did before the pager.
const PAGER: usize = 2;
/// The waits, among `APP_NAMES`.
const WAITS: usize = 3;
/// The keyed app, among `APP_NAMES`: made in the first pass, after the waits, so its key is written and its jobs asked
/// within the storm, and not only once the faults stop.
const KEYED: usize = 4;
/// The teller, among `APP_NAMES`: made in the first pass, after the keyed app, so its tells go out within the storm.
const TELLER: usize = 5;
/// The handle of each person's own per-user key in each app: a name, not a bound.
const OWN_KEY: &str = "token";
/// The handle of the key the platform writes in each app: a name, not a bound.
const APP_KEY: &str = "api_token";
/// How many letters the value of each person's own key holds, each the seed's: a size, not a bound.
const OWN_KEY_VALUE_CHARS: usize = 24;
/// The code the API refuses a write with that the app's policy does not permit its caller (`ControlRefusal::PolicyRefused`,
/// S-POLICY-06): a name.
const NOT_PERMITTED: &str = "not_allowed";
/// The operator's object store, off every node, where each node's vault keeps the key table and the sealed values, as
/// a node is told of it (`--vault-store`): its host, the address the run's one outside world gives that name, and its
/// address with the path every object's name starts with. Names, not bounds.
const STORE_HOST: &str = "store.cluster.example";
const STORE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40));
const STORE: &str = "http://store.cluster.example/vault";
/// The cluster's name, one segment, which every key's object on the store is under (serve's `--bucket`): a name.
const CLUSTER: &str = "suite-cluster";
/// The cluster's own API, as its operator names it to each node (serve's `--api-name`), and the address the run's one
/// outside world gives that name: each node's egress refuses an app's call to it, on every hop (S-DOOR-07, A1-18,
/// DST-FINDINGS 190). Names, not bounds.
const API_HOST: &str = "api.cluster.example";
const API_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 62));

impl Judge {
    /// The run is over: every invariant's last look, at what an observer saw of it once its quiet phase was over, with
    /// no handle to the run.
    pub fn at_the_end(&self, seen: Snapshot) -> Result<(), Failure> {
        // What a written schedule held to S-CLUSTER-03 once the faults were over (grants_wait.rs).
        if let Some(watch) = &self.watch {
            watch.judged().map_err(|message| Failure {
                seed: seen.seed,
                transition: seen.transition,
                message,
                trace: seen.trace.clone(),
            })?;
        }
        let last_looks = self.invariants.iter().try_for_each(|invariant| {
            let covers = invariant.covers().join(", ");
            invariant.at_the_end(&seen).map_err(|broken| Failure {
                seed: seen.seed,
                transition: seen.transition,
                message: format!(
                    "{} ({covers}) broke at the run's end: {}",
                    broken.invariant, broken.what
                ),
                trace: seen.trace.clone(),
            })
        });
        // The seed's report, once each invariant has had its last look, broken or not.
        self.report(seen.seed);
        // The seed's receipts, on one line `temper-v2 dst` reads (tools/temper-v2/src/dst.rs `RECEIPTS`), the trace
        // holding nothing of it: how many the audit's look after the storm held to the bucket, under the faults (none
        // for a run with no storm), and how many of the answers heard in the quiet phase its look after it held (none
        // when the run ended before that look gave its counts).
        let say_receipts = |after_healing: Option<u64>| {
            let said = |count: Option<u64>| count.map_or_else(|| "-".to_owned(), |count| count.to_string());
            eprintln!(
                "receipts: {} {}",
                said(self.under_faults.map(|under| under.receipts)),
                said(after_healing)
            );
        };
        if let Err(failure) = last_looks {
            say_receipts(None);
            return Err(failure);
        }
        // The audit looks again, by its same rules, at every answer the client heard, the quiet phase's among them, and
        // says how much it judged by each rule, as the invariants that count do: a line on stderr the trace holds
        // nothing of.
        let fails = |message| Failure {
            seed: seen.seed,
            transition: seen.transition,
            message,
            trace: seen.trace.clone(),
        };
        let heard_under_faults = self.under_faults.map_or(0, |under| under.heard);
        let looked = super::audit::after_the_quiet_phase(
            &seen,
            self.floor_at_the_end,
            (&self.other_writes, &self.made_by),
            heard_under_faults,
        );
        say_receipts(looked.as_ref().ok().map(|([_, after], _)| after.receipts));
        let ([under, after], floor) = looked.map_err(fails)?;
        eprintln!(
            "note: seed {} audit judged: of the answers heard under the faults {under:?}, after them {after:?}",
            seen.seed
        );
        // A storm that asks again in its quiet phase holds a receipt among the answers heard in it.
        floor.map_err(fails)
    }

    /// What the invariant of this name has judged so far, by its kinds (`Invariant::judged`); none if no invariant of
    /// the run has that name.
    #[must_use]
    pub fn judged_by(&self, name: &str) -> Vec<(&'static str, u64)> {
        self.invariants
            .iter()
            .find(|invariant| invariant.name() == name)
            .map(|invariant| invariant.judged())
            .unwrap_or_default()
    }

    /// What each invariant has judged so far, by its kinds (`Invariant::judged`), in the order of `invariants`.
    fn judged_now(&self) -> Vec<Vec<(&'static str, u64)>> {
        self.invariants.iter().map(|invariant| invariant.judged()).collect()
    }

    /// What each invariant that names what it judges has judged since `before` (`judged_now`), as `<invariant> judged
    /// <count> <kind>, ...`, every kind of its own named, those it judged none of since as 0.
    fn judged_since(&self, before: &[Vec<(&'static str, u64)>]) -> Vec<String> {
        let mut said = vec![];
        for (at, invariant) in self.invariants.iter().enumerate() {
            let now = invariant.judged();
            if now.is_empty() {
                continue;
            }
            let was = before.get(at).map_or(&[][..], Vec::as_slice);
            let each: Vec<String> = now
                .iter()
                .map(|(kind, count)| {
                    let then = was.iter().find(|(one, _)| one == kind).map_or(0, |(_, then)| *then);
                    format!("{} {kind}", count.saturating_sub(then))
                })
                .collect();
            said.push(format!("{} judged {}", invariant.name(), each.join(", ")));
        }
        said
    }

    /// The seed's report of how much each invariant that counts judged, at the run's end: a line on stderr for each,
    /// which `temper-v2 dst` reads past as a note, and which the trace holds nothing of. One that judged nothing says so
    /// (`invariant::said_of`). A run that fails before its end look reports nothing, as it passes nothing. And for each
    /// invariant that covers a SPEC ID, how many events it judged in all, in the one form `temper-v2 dst` keeps
    /// (`judged: <invariant> <count>`), so that a pass on which it judged none counts for none of its covers.
    fn report(&self, seed: u64) {
        for said in self
            .invariants
            .iter()
            .filter_map(|invariant| invariant::said_of(invariant.as_ref()))
        {
            eprintln!("note: seed {seed} judged: {said}");
        }
        for invariant in self
            .invariants
            .iter()
            .filter(|invariant| !invariant.covers().is_empty())
        {
            let judged = invariant
                .judged()
                .iter()
                .fold(0_u64, |all, (_, count)| all.saturating_add(*count));
            eprintln!("judged: {} {judged}", invariant.name());
        }
    }
}

/// One storm's run: production's nodes under the seed's faults, and the judge that watches them.
pub struct Run {
    pub sim: Sim<PlatformMachine>,
    pub judge: Judge,
    /// The storm it is a run of: its apps, its mix of steps and its invariants.
    shape: &'static Storm,
    pub swarm: Swarm,
    /// The run's one outside world, the same the nodes reach, where the keyed app's destination is told how to answer.
    outside: Outside,
    /// The HTTP front each node's program runs.
    pub front: Front,
    /// The platform's issuer, as the cluster's first start records it.
    pub platform: Issuer,
    /// Each tenant the platform made through the front, and what was made in it.
    pub made: Vec<Made>,
    draw: Schedule,
    /// Which of a tenant's people asks a storm move, on a stream of its own.
    people_draw: Schedule,
    /// What each grant step asks, on a stream of its own.
    grants_draw: Schedule,
    /// What each read step asks, on a stream of its own.
    reads_draw: Schedule,
    /// What each step that asks a move again under its key asks, on a stream of its own.
    again_draw: Schedule,
    /// What each step that makes a new record asks, on a stream of its own, and how many such steps it has made, which
    /// names each one's record.
    make_draw: Schedule,
    /// The time step's draws (`Run::time_passes`), from a stream of their own, so no other draw moves.
    time_draw: Schedule,
    /// Which person asks a ledger's post by its clerk (`BY_A_CLERK_ONE_IN`), from a stream of its own.
    clerk_draw: Schedule,
    /// Each give or take of a ledger's clerk role the client heard committed, in order: the ledger's place, the person,
    /// and whether it was a give.
    clerks_told: Vec<(Place, usize, bool)>,
    /// Whether a takeover is followed by S-COMMIT-01's race at its new holder (`STEPPED_BACK_ONE_IN`), and where that
    /// holder's clock steps back to (`Run::a_new_holders_clock_steps_back`), from a stream of its own, so no other draw
    /// moves.
    back_draw: Schedule,
    /// The epoch each of the storm's counter records' owner record named when the storm last looked, after a step, by
    /// its actor: one that names a later epoch since is a takeover (`Run::after_a_takeover`).
    epochs: BTreeMap<String, u64>,
    made_new: u64,
    /// A written schedule's own setup runs now, with the run's faults still held
    /// (`Run::start_set_up_with_its_own_before_the_faults`): its moves go with the install path's mark.
    own_setup: bool,
    asked: u64,
    /// Each actor a caller has written to, with its app's place, its record's type and its id.
    written: Vec<(String, (Place, String, String))>,
    /// Each actor the client heard one of its moves commit on, so a record that is there: what a move but a make is drawn
    /// on, beside one slot for a record asked of and not heard made, or a fresh one.
    committed_on: BTreeSet<String>,
    /// Each record's status as the client last heard it: the one its last committed move left, by that move's action's
    /// status writes in its app's IR, until a move on it is refused for its status or as of no such record, or one may
    /// leave more than one status. What the client never hears can have moved it on since: a timer's fire, a follow-on,
    /// another caller's move, or a move in flight beside this one, which is kept in the order its answer came.
    heard_status: BTreeMap<String, Name>,
    /// How many moves were drawn among those their record's heard status takes, by record type, for the seed's note.
    by_status: BTreeMap<String, u64>,
    /// Each tenant's installed apps, which the storm's callers ask of.
    pub places: Vec<Tenant>,
    /// Where each app a written schedule installs beyond the storm's own was installed, in the first tenant made, by
    /// its place among them (`start_set_up_before_the_faults`): none until its deploy goes through.
    pub more: Vec<Option<Place>>,
    /// Their readable names, by the same places.
    more_names: Vec<&'static str>,
    /// The ledger's place among `fixtures`, past the suite's six and a written schedule's own, when the storm installs it
    /// (it lists `LEDGER_NAME`): each tenant makes one.
    ledger_at: Option<usize>,
    /// The storm's apps, by `APP_NAMES`, as the one loader made them, with what admission journals on each, and then a
    /// written schedule's own.
    fixtures: Vec<Loaded>,
    /// What of the install path has not yet gone through.
    pending: Vec<Pending>,
    /// The key of each request of the install path that has gone through: one that goes through again under its key
    /// has come back after it went through.
    gone_through: BTreeSet<String>,
    /// What each request of the install path that has gone through is (`Run::what_it_is`): its kind, tenant and app, a
    /// tenant's making by the made number it gives. The install path holds one of each, so one that goes through again
    /// as the same, under a key of its own, was queued twice.
    gone_through_as: BTreeSet<String>,
    /// Each actor one of the storm's callers asked of at a node's request handler.
    callers: Vec<String>,
    /// How many requests of the install path the run has made, each with its tries.
    install_requests: usize,
    /// How many of them went through.
    installs_through: usize,
    /// The status the last of them was answered with, or `None` for no answer.
    last_install_heard: Option<u16>,
    /// Each of the storm's moves begun and left in flight at the fronts (`begin`), by its caller's number, with where its
    /// first try went.
    flying: Vec<(u64, Request, To)>,
    /// Each keyed move at a node's front whose caller the front told nothing (a 503, or no answer), by its request and
    /// where it was sent, in the order its caller's tries ended: what such a storm asks again in its quiet phase
    /// (`Storm::asks_again_in_the_quiet`), its shell's asks of its record or not.
    told_nothing: Vec<(To, Request)>,
    /// How far a storm that asks again in its quiet phase reached under its faults (`Reach`), from the faults' start to
    /// the storm's end: `None` before and after, and for a storm whose quiet phase does not ask again.
    reach: Option<Reach>,
    /// Which of its tenant's people first asked each move under its key, as the front signs it in.
    asked_as: BTreeMap<String, usize>,
    /// Each made tenant whose pager is to be made once the start's first pass at the install path is over.
    pagers_after_the_first_pass: Vec<usize>,
    /// Whether the start's first pass at the install path is over.
    first_pass_over: bool,
    /// The draws of callers who ask across what they may (callers_across.rs).
    pub across: super::callers_across::Draws,
}

/// How a run's simulator is started: with the seed's faults on from its first step, or held (the storm's, and a written
/// schedule's set up before its faults).
type SimStart = fn(u64, Options, &mut Judge) -> Result<Sim<PlatformMachine>, Failure>;

/// What a cluster an earlier release ran left, for a run that starts where it stopped, as a cluster upgraded in place
/// does (S-EVOLVE-04): the bucket's objects, the files its operator's runs of admission journaled, and what its setup
/// made. The seed whose run left it names its nodes, its issuers, its root key and its store, so a run of any seed
/// starts on the cluster that seed's run left; the run's own seed draws its faults and its steps.
pub struct Upgraded {
    pub identity: u64,
    pub objects: Vec<(String, Vec<u8>)>,
    /// Each file journaled: its app's place in the store, its bundle, its name and its text.
    pub journaled: Vec<(String, String, String, String)>,
    /// Each tenant its setup made: its id, its apps by their places in it, and the id its person goes by.
    pub made: Vec<MadeBefore>,
}

/// A tenant an earlier release's setup made: its id, its apps by their places in it, and the id its person goes by.
pub type MadeBefore = (String, Vec<(usize, String)>, Option<String>);

impl Run {
    /// The seed's cluster up for a storm (`EVERY_INVARIANT`, or a focused storm of decision 208), holding its apps,
    /// with the seed's faults held until its setup has installed them (`Run::storm`, decision 207), as temperd's own
    /// storm starts from ready actors.
    /// The installs storm's (`Storm::sets_up_under_its_faults`) is under the seed's faults from its first step instead.
    pub fn start_for_the_storm(seed: u64, shape: &'static Storm) -> Result<Self, Ending> {
        if shape.sets_up_under_its_faults {
            return Self::starting(seed, shape, vec![], |seed, options, judge| {
                Sim::<PlatformMachine>::start(seed, options, judge)
            });
        }
        Self::starting(seed, shape, vec![], |seed, options, judge| {
            Sim::<PlatformMachine>::start_with_faults_held(seed, options, judge)
        })
    }

    /// The seed's cluster up, holding the storm's apps and these, installed by the storm's own setup with the seed's
    /// faults held (`set_up_before_the_faults`), and then the faults begun: a written schedule's whose subject is not
    /// installing, as temperd's scripted scenarios set up their actors first (decision 207). It hands back a run only
    /// once its faults are on, so no step of the schedule's own comes before them; a setup that fails ends the run.
    pub fn start_set_up_before_the_faults(seed: u64, more: Vec<(&'static str, Loaded)>) -> Result<Self, Ending> {
        let mut run = Self::starting(seed, &A_WRITTEN_SCHEDULE, more, |seed, options, judge| {
            Sim::<PlatformMachine>::start_with_faults_held(seed, options, judge)
        })?;
        let begun = run.set_up_before_the_faults().map(|()| run.sim.begin_faults());
        match begun {
            Ok(Ok(())) => Ok(run),
            Ok(Err(why)) => Err(run.ended(Some(run.failed(why)))),
            Err(failure) => Err(run.ended(Some(failure))),
        }
    }

    /// As [`Self::start_set_up_before_the_faults`], and then the schedule's own setup, `own`, with the faults still held:
    /// the records its subject is to find, made through the front, each request under the install path's mark
    /// ([`Self::a_held_setup_move`]), as temperd's scripted scenarios set up their actors before their faults (decision
    /// 207, as focus ruled for t-v2-deploy-accepted-never-served). `own` measures nothing: every step its schedule
    /// measures comes once the faults have begun, and no move after that carries the mark. A setup that fails ends the
    /// run.
    pub fn start_set_up_with_its_own_before_the_faults<T>(
        seed: u64,
        more: Vec<(&'static str, Loaded)>,
        own: impl FnOnce(&mut Self) -> Result<T, Failure>,
    ) -> Result<(Self, T), Ending> {
        let mut run = Self::starting(seed, &A_WRITTEN_SCHEDULE, more, |seed, options, judge| {
            Sim::<PlatformMachine>::start_with_faults_held(seed, options, judge)
        })?;
        let set_up = run.set_up_before_the_faults().and_then(|()| {
            run.own_setup = true;
            let made = own(&mut run);
            run.own_setup = false;
            made
        });
        let begun = set_up.map(|made| run.sim.begin_faults().map(|()| made));
        match begun {
            Ok(Ok(made)) => Ok((run, made)),
            Ok(Err(why)) => Err(run.ended(Some(run.failed(why)))),
            Err(failure) => Err(run.ended(Some(failure))),
        }
    }

    /// A POST of a written schedule's own setup, signed as this person, under its key, while its faults are still held
    /// (`Run::start_set_up_with_its_own_before_the_faults`): the install path's mark goes with it, so the fronts and the
    /// nodes take it then. Once the faults have begun no move carries it, and asking one ends the run. Its answer is the
    /// last try's, or none if no node took work in all that time.
    pub fn a_held_setup_move(
        &mut self,
        (issuer, subject): &(Issuer, String),
        (path, key): (&str, &str),
        body: &str,
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        // Only the written setup's moves go held: one asked once its faults have begun fails the run, whatever asked it
        // (focus's ruling on decision 207, bound 2).
        if !self.own_setup || !self.sim.faults_held() {
            return Err(self.failed(format!(
                "a written schedule's own setup asked POST {path} once its faults had begun (decision 207)"
            )));
        }
        let signer = Signer {
            issuer: issuer.clone(),
            audience: AUDIENCE.to_owned(),
            subject: subject.clone(),
            program: None,
        };
        let pass = HeldPass::of_the_install_path();
        let (_, heard) =
            self.at_the_front_by(To::Any, ("POST", path), (key, &[]), (Some(&signer), Some(pass)), body)?;
        Ok(heard)
    }

    /// As [`Self::start_set_up_before_the_faults`], its nodes under the small-cap profile
    /// (`A_WRITTEN_SCHEDULE_UNDER_SMALL_CAPS`).
    pub fn start_under_small_caps(seed: u64, more: Vec<(&'static str, Loaded)>) -> Result<Self, Ending> {
        let mut run = Self::starting(
            seed,
            &A_WRITTEN_SCHEDULE_UNDER_SMALL_CAPS,
            more,
            Sim::<PlatformMachine>::start_with_faults_held,
        )?;
        let begun = run.set_up_before_the_faults().map(|()| run.sim.begin_faults());
        match begun {
            Ok(Ok(())) => Ok(run),
            Ok(Err(why)) => Err(run.ended(Some(run.failed(why)))),
            Err(failure) => Err(run.ended(Some(failure))),
        }
    }

    /// The cluster an earlier release's run left (`Upgraded`) up again under this release, nothing installed since, and
    /// the seed's faults begun once its nodes boot: what the earlier run made is the run's own, as its setup left it.
    pub fn start_upgraded(seed: u64, from: Upgraded) -> Result<Self, Ending> {
        let mut run = Self::starting_from(seed, &A_WRITTEN_SCHEDULE, vec![], Some(from), |seed, options, judge| {
            Sim::<PlatformMachine>::start_with_faults_held(seed, options, judge)
        })?;
        match run.sim.begin_faults() {
            Ok(()) => Ok(run),
            Err(why) => Err(run.ended(Some(run.failed(why)))),
        }
    }

    /// The seed's cluster up for a run of this storm, holding its apps and these, its simulator started by `start`:
    /// under the seed's faults from its first step, or with them held, for the storm (`start_for_the_storm`) and a
    /// written schedule set up before its faults (`start_set_up_before_the_faults`).
    fn starting(
        seed: u64,
        shape: &'static Storm,
        more: Vec<(&'static str, Loaded)>,
        start: SimStart,
    ) -> Result<Self, Ending> {
        Self::starting_from(seed, shape, more, None, start)
    }

    /// As [`Self::starting`], on what an earlier release's run left if `from`, under that run's seed's names.
    fn starting_from(
        seed: u64,
        shape: &'static Storm,
        more: Vec<(&'static str, Loaded)>,
        from: Option<Upgraded>,
        start: SimStart,
    ) -> Result<Self, Ending> {
        let identity = from.as_ref().map_or(seed, |from| from.identity);
        // The cluster's shape and names are the identity's; what the run draws is its own seed's.
        let swarm = Swarm {
            seed,
            ..Swarm::of(identity, shape)
        };
        let refused = |why: String| Ending::failed(String::new(), why);
        let (counter, relay) = (apps::counter().map_err(refused)?, apps::relay().map_err(refused)?);
        let pager = apps::pager().map_err(refused)?;
        let waits = apps::waits().map_err(refused)?;
        let keyed = apps::keyed().map_err(refused)?;
        let teller = apps::teller().map_err(refused)?;
        let (more_names, more): (Vec<&'static str>, Vec<Loaded>) = more.into_iter().unzip();
        let ledger = if shape.apps.contains(&LEDGER_NAME) {
            Some(apps::ledger().map_err(refused)?)
        } else {
            None
        };
        let ledger_at = ledger.as_ref().map(|_| APP_NAMES.len().saturating_add(more.len()));
        // Every node is configured with the platform's issuer, and its own start records it (S-CLUSTER-02).
        let platform = Issuer::drawn(identity, "https://operator.example/", 1);
        let operator = OperatorConfig {
            platform_issuer: Some(ConfiguredIssuer {
                issuer: platform.name.clone(),
                keys: platform.keys_value(),
            }),
        };
        // A node finds a bundle it was not started with where admission journals, as temper-serve's program does: in
        // a store of this storm's own, which holds what its operator admitted for each app and nothing else.
        let at = format!("admission's store of the storm of seed {identity}");
        apps::a_new_store(&at);
        let (preloaded, made_before, stored_before) = match from {
            Some(from) => {
                let mut stored_before = vec![];
                for (place, bundle, name, text) in &from.journaled {
                    apps::journal_as(&at, place, bundle, (name, text));
                    // The app each bundle stored at the release before is, as the kernel's one reader serves it, and
                    // the control actor serving it, so the judges know a commit that names it as they know the storm's.
                    let record = name.ends_with(".verdict").then(|| VerdictRecord::read(text)).flatten();
                    let table = record
                        .and_then(|record| record.stored)
                        .and_then(|ir| table_of_stored(&ir).ok());
                    let control = format!("{place}{CONTROL_ACTOR}");
                    stored_before.extend(table.map(|table| (control, bundle.clone(), table.app().clone())));
                }
                (from.objects, Some(from.made), stored_before)
            }
            None => (vec![], None, vec![]),
        };
        let left_before: BTreeSet<String> = preloaded
            .iter()
            .filter_map(|(key, _)| key.strip_prefix("actors/")?.split('/').next())
            .map(str::to_owned)
            .collect();
        let store = BundleStore {
            at: at.clone(),
            read: apps::stored,
        };
        // The run's one outside world, under the seed's faults: the pager's destination answers there, an app a node
        // finds in its store reaches its own declared request handlers in it, as outside work does in production, and the operator's
        // store is in it, which each node's vault reaches. The root key every node is configured with is what its routes,
        // its key table and its vault read.
        let world = Outside::new(seed);
        let (keeper, [a, b, c, d]) = KEEPER;
        world.name(keeper, vec![vec![IpAddr::V4(Ipv4Addr::new(a, b, c, d))]]);
        world.name(STORE_HOST, vec![vec![STORE_ADDRESS]]);
        world.name(API_HOST, vec![vec![API_ADDRESS]]);
        let (keyed_host, [a, b, c, d]) = KEYED_DESTINATION;
        world.name(keyed_host, vec![vec![IpAddr::V4(Ipv4Addr::new(a, b, c, d))]]);
        // Each teller destination's status query answers done or not, by the seed, at every query.
        let mut statuses = Schedule::stream(seed, "suite storm tell statuses");
        for (host, [a, b, c, d]) in TELLER_DESTINATIONS {
            let at = IpAddr::V4(Ipv4Addr::new(a, b, c, d));
            world.name(host, vec![vec![at]]);
            let status = [Answer::plain(200, "ok"), Answer::plain(404, "")][statuses.choose(2)].clone();
            world.answer(at, TELL_STATUS, status);
        }
        let (elsewhere, [a, b, c, d]) = TELL_ELSEWHERE;
        world.name(elsewhere, vec![vec![IpAddr::V4(Ipv4Addr::new(a, b, c, d))]]);
        world.keeps_objects(STORE_ADDRESS);
        let outside = world.clone();
        let root = front::cluster_root(identity);
        // Its operator names the kernel commit its nodes run, as one names a development build's to serve when no
        // release stamped one (`--kernel-commit`), drawn from the seed: each node says it in its status (S-CLUSTER-07).
        let options = Options {
            nodes: swarm.nodes.clone(),
            operator,
            store: Some(store),
            kernel_commit: Some(a_kernel_commit(identity)),
            preloaded,
            outside: Some(OutsideWork {
                world: world.clone(),
                integrations: vec![],
            }),
            root_key: Some(root),
            api_names: vec![API_HOST.to_owned()],
            vault: Some(VaultAt {
                store: STORE.to_owned(),
                cluster: CLUSTER.to_owned(),
                world,
            }),
            ..Options::weighted_for_a_storm(seed, shape.focus)
        };
        let mut judge = Judge {
            invariants: (shape.judges)(),
            heard: HeardLog::default(),
            asking: vec![],
            ends: vec![],
            moments: 0,
            sent_from: BTreeMap::new(),
            runs: vec![],
            control_commits: vec![],
            calls: BTreeMap::new(),
            sending_now: None,
            heard_while_sending: vec![],
            actors: vec![],
            apps: [&counter, &relay, &pager, &waits, &keyed, &teller]
                .into_iter()
                .chain(&more)
                .chain(&ledger)
                .map(|loaded| (loaded.hash.clone(), loaded.app.clone()))
                .chain(stored_before.iter().map(|(_, hash, app)| (hash.clone(), app.clone())))
                .collect(),
            // Each control actor whose app a node serves, with the hash of the bundle it serves, as its deploy goes
            // through or as the release before left it.
            served: stored_before
                .into_iter()
                .map(|(control, hash, _)| (control, hash))
                .collect(),
            by_a_shell: vec![],
            told_nothing: vec![],
            other_writes: vec![],
            made_by: BTreeMap::new(),
            under_faults: None,
            nothing_asked: None,
            listened: None,
            stopped: vec![],
            watch: None,
            moves: vec![],
            tried: vec![],
            taken: vec![],
            decoded: invariant::DecodedLogs::default(),
            controls: invariant::Controls::default(),
            outside: vec![],
            committed: vec![],
            changed: BTreeSet::new(),
            restoring: BTreeSet::new(),
            commits_at: BTreeMap::new(),
            looked: (0, 0, 0),
            floor_at_the_end: shape.asks_again_in_the_quiet,
            profile: shape.profile,
        };
        for invariant in &judge.invariants {
            invariant.left_before(&left_before);
        }
        let mut sim =
            start(seed, options, &mut judge).map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        // A node's outside work reads a found app's modules from the storm's store, as serve's reads its `--stores`.
        sim.reading_modules_in(ModulesStore {
            read_modules: apps::modules_named,
            read_artefact: apps::beside,
        });
        let mut run = Self {
            sim,
            judge,
            shape,
            front: Front::of(seed, root, &at, shape.profile),
            platform,
            made: vec![],
            draw: Schedule::stream(seed, "suite storm steps"),
            people_draw: Schedule::stream(seed, "suite storm people"),
            grants_draw: Schedule::stream(seed, "suite storm grants"),
            reads_draw: Schedule::stream(seed, "suite storm reads"),
            again_draw: Schedule::stream(seed, "suite storm key again"),
            make_draw: Schedule::stream(seed, "suite storm make"),
            time_draw: Schedule::stream(seed, "suite storm time"),
            clerk_draw: Schedule::stream(seed, "suite storm clerks"),
            clerks_told: vec![],
            back_draw: Schedule::stream(seed, "suite storm clock back"),
            epochs: BTreeMap::new(),
            made_new: 0,
            own_setup: false,
            asked: 0,
            written: vec![],
            committed_on: BTreeSet::new(),
            heard_status: BTreeMap::new(),
            by_status: BTreeMap::new(),
            places: vec![],
            more: vec![None; more.len()],
            more_names,
            ledger_at,
            fixtures: [counter, relay, pager, waits, keyed, teller]
                .into_iter()
                .chain(more)
                .chain(ledger)
                .collect(),
            outside: outside.clone(),
            pending: vec![],
            gone_through: BTreeSet::new(),
            gone_through_as: BTreeSet::new(),
            callers: vec![],
            install_requests: 0,
            installs_through: 0,
            last_install_heard: None,
            flying: vec![],
            told_nothing: vec![],
            reach: None,
            asked_as: BTreeMap::new(),
            pagers_after_the_first_pass: vec![],
            first_pass_over: false,
            across: super::callers_across::Draws::of(seed),
            swarm,
        };
        if let Some(made) = made_before {
            run.made_as_before(identity, made)
                .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
            return Ok(run);
        }
        for _ in 0..run.swarm.tenants {
            run.pending_install(Install::Tenant);
        }
        run.found()
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        Ok(run)
    }

    /// The install path, each of its requests tried once, in its order, under the seed's faults: the platform makes each
    /// of the storm's tenants and binds its issuer, and one of that tenant's people makes each of the storm's apps in it
    /// and proposes its bundle. What a fault keeps from going through stays to be drawn again (`Kind::Install`,
    /// `Kind::Deploy`), and the storm goes on with what was made.
    /// Each made tenant's pager comes after that pass, at the back of what the install path still has to send: a second
    /// loop tries each of its requests once, its App and the Deploy that App's going through brings, as the first pass
    /// tries the others, so the install path takes two requests a tenant more and the counter's and relay's come first,
    /// as they did before it.
    fn found(&mut self) -> Result<(), Failure> {
        let mut at = 0;
        while at < self.pending.len() {
            if !self.install(at)? {
                at = at.saturating_add(1);
            }
        }
        self.first_pass_over = true;
        for tenant in std::mem::take(&mut self.pagers_after_the_first_pass) {
            self.pending_install(Install::App(tenant, PAGER));
        }
        while at < self.pending.len() {
            if !self.install(at)? {
                at = at.saturating_add(1);
            }
        }
        Ok(())
    }

    /// What an earlier release's setup made, as this run's own: each tenant, its issuer as the setup bound it, its
    /// person, and each of its apps at its place, as the install path records them once adopted.
    fn made_as_before(&mut self, identity: u64, made: Vec<MadeBefore>) -> Result<(), Failure> {
        for (tenant, apps, person) in made {
            let issuer = Issuer::drawn(identity, &format!("https://t{tenant}.example/site"), 1);
            let at = self.made.len();
            self.made.push(Made {
                tenant,
                issuer,
                apps: apps.clone(),
                person,
            });
            let mut installed = Tenant {
                counter: None,
                relay: None,
                pager: None,
                waits: None,
                keyed: None,
                teller: None,
                ledger: None,
            };
            for (app, _) in apps {
                let Some(place) = self.place_of(at, app)? else {
                    continue;
                };
                match app {
                    0 => installed.counter = Some(place),
                    PAGER => installed.pager = Some(place),
                    WAITS => installed.waits = Some(place),
                    KEYED => installed.keyed = Some(place),
                    TELLER => installed.teller = Some(place),
                    1 => installed.relay = Some(place),
                    _ => {}
                }
            }
            self.places.push(installed);
        }
        Ok(())
    }

    /// A request of the install path, to be sent under a key of its own.
    fn pending_install(&mut self, is: Install) {
        let key = self.a_key();
        self.pending.push(Pending {
            is,
            key,
            after: None,
            asks: 0,
        });
    }

    /// The first request of the install path not yet gone through that `this` takes, tried, and put at the back if it
    /// did not go through; with none, a step of the seed's own schedule.
    fn install_next(&mut self, this: impl Fn(Install) -> bool) -> Result<(), Failure> {
        let Some(at) = self.pending.iter().position(|pending| this(pending.is)) else {
            return self.steps(1);
        };
        // One that did not go through goes to the back, under its key, so the next step's try is another's: one request
        // a fault keeps failing does not keep the rest of the install path from being tried (seeds 13, 16, 24, 41, 54
        // and 59 at ea61b45a2, each of which retried its first pending request alone).
        if !self.install(at)? && at < self.pending.len() {
            let tried = self.pending.remove(at);
            self.pending.push(tried);
        }
        Ok(())
    }

    /// One request of the install path, by its tries at a node's front under its key (`at_ingress`), and what it made if
    /// it went through: then it is done, and what comes next of the install path is to be sent. Says whether it went.
    fn install(&mut self, at: usize) -> Result<bool, Failure> {
        let Some(Pending { is, key, after, .. }) = self.pending.get(at).cloned() else {
            return Ok(false);
        };
        let queued_under = key.clone();
        self.install_requests = self.install_requests.saturating_add(1);
        if let Some(pending) = self.pending.get_mut(at) {
            pending.asks = pending.asks.saturating_add(1);
        }
        let platform = (self.platform.clone(), "platform".to_owned(), "operator".to_owned());
        let made = match is {
            Install::Tenant => None,
            Install::Issuer(tenant)
            | Install::App(tenant, _)
            | Install::Deploy(tenant, _)
            | Install::Whom(tenant, _)
            | Install::OwnKey(tenant, _)
            | Install::TheAppsKey(tenant, _)
            | Install::AnothersKey(tenant, _)
            | Install::AppKey(tenant, _)
            | Install::PersonsKey(tenant)
            | Install::Adopted(tenant, ..) => {
                let Some(made) = self.made.get(tenant).cloned() else {
                    return Ok(false);
                };
                Some(made)
            }
        };
        let person = made.as_ref().map(|made| {
            let subject = person_of(0, &made.tenant);
            (made.issuer.clone(), AUDIENCE.to_owned(), subject)
        });
        let mut headers = vec![];
        let mut method = "POST";
        let (path, signer, body) = match (is, made.as_ref(), person) {
            (Install::Tenant, _, _) => ("/tenants".to_owned(), platform, "{}".to_owned()),
            (Install::Issuer(_), Some(made), _) => (
                format!("/tenants/{}/issuers", made.tenant),
                platform,
                made.issuer.binding(AUDIENCE),
            ),
            (Install::App(_, app), Some(_), Some(person)) => {
                let readable = APP_NAMES
                    .get(app)
                    .or_else(|| (Some(app) == self.ledger_at).then_some(&LEDGER_NAME))
                    .or_else(|| self.more_names.get(app.saturating_sub(APP_NAMES.len())))
                    .copied()
                    .unwrap_or_default();
                (
                    "/apps".to_owned(),
                    person,
                    format!(r#"{{"readable_name":"{readable}"}}"#),
                )
            }
            (Install::Deploy(tenant, app), Some(made), Some(person)) => {
                let Some(place) = self.place_of(tenant, app)? else {
                    return Ok(false);
                };
                let Some(id) = made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id) else {
                    return Ok(false);
                };
                let Some(fixture) = self.fixtures.get(app) else {
                    return Ok(false);
                };
                // The operator runs admission on the bundle for this app before its people propose it.
                apps::admit(&self.front.store, &place.actor(""), fixture);
                (format!("/apps/{id}/bundles"), person, fixture.written.clone())
            }
            (Install::Whom(_, app), Some(made), Some(person)) => {
                let Some(id) = made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id) else {
                    return Ok(false);
                };
                (
                    "/api/authorize".to_owned(),
                    person,
                    format!(r#"{{"app":"{id}","moves":[]}}"#),
                )
            }
            (
                Install::OwnKey(tenant, app) | Install::TheAppsKey(tenant, app) | Install::AnothersKey(tenant, app),
                Some(made),
                Some(person),
            ) => {
                let (Some(id), Some(user)) = (
                    made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id),
                    made.person.as_ref(),
                ) else {
                    return Ok(false);
                };
                // A person's first write of a key, at version 0, its value the seed's.
                headers.push((
                    temper_api::kernel_routes::VAULT_EXPECTED_HEADER.to_owned(),
                    "0".to_owned(),
                ));
                let (user, whose) = match is {
                    Install::OwnKey(..) => (Some(user.clone()), "own"),
                    Install::AnothersKey(..) => (Some(format!("other-than-{user}")), "another's"),
                    _ => (None, "the app's"),
                };
                if let Some(user) = user {
                    headers.push((temper_api::kernel_routes::VAULT_USER_HEADER.to_owned(), user));
                }
                let value = a_value(self.swarm.seed, &format!("suite {whose} key of {tenant}, {app}"));
                (format!("/apps/{id}/vault/{OWN_KEY}"), person, value)
            }
            (Install::AppKey(tenant, app), Some(made), _) => {
                let Some(id) = made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id) else {
                    return Ok(false);
                };
                // The platform's first write of the app's own key, at version 0, its value the seed's.
                headers.push((
                    temper_api::kernel_routes::VAULT_EXPECTED_HEADER.to_owned(),
                    "0".to_owned(),
                ));
                let value = a_value(self.swarm.seed, &format!("suite the platform's key of {tenant}, {app}"));
                (
                    format!("/tenants/{}/apps/{id}/vault/{APP_KEY}", made.tenant),
                    platform,
                    value,
                )
            }
            (Install::PersonsKey(_), Some(made), Some(person)) => {
                let Some(id) = made.apps.iter().find(|(made, _)| *made == KEYED).map(|(_, id)| id) else {
                    return Ok(false);
                };
                // The app's first write of its own key, at version 0, its value the one inv_keys.rs looks for.
                headers.push((
                    temper_api::kernel_routes::VAULT_EXPECTED_HEADER.to_owned(),
                    "0".to_owned(),
                ));
                (
                    format!("/apps/{id}/vault/{}", super::inv_keys::KEY_HANDLE),
                    person,
                    super::inv_keys::KEY_CANARY.to_owned(),
                )
            }
            (Install::Adopted(_, app, _), Some(made), _) => {
                let Some(id) = made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id) else {
                    return Ok(false);
                };
                method = "GET";
                let path = match &after {
                    Some(version) => format!("/status/{id}?after={version}"),
                    None => format!("/status/{id}"),
                };
                (path, platform, String::new())
            }
            _ => return Ok(false),
        };
        // A read of who one is, or of a status, takes no key, since it changes nothing.
        let key = if matches!(is, Install::Whom(..) | Install::Adopted(..)) {
            String::new()
        } else {
            key
        };
        // A write the app's policy refuses is through once it is refused so, and one that goes through ends the run.
        let refused = matches!(is, Install::TheAppsKey(..) | Install::AnothersKey(..));
        // The install path's mark, made here for this request alone and handed with it: while the faults are held, the
        // fronts take a caller only with one, and a node an ask only under one (decision 207, `temper_sim::HeldPass`).
        let pass = HeldPass::of_the_install_path();
        let heard = if refused {
            self.at_ingress_refused_only_as(
                (method, &path),
                (&key, &headers),
                &signer,
                &body,
                (&[NOT_PERMITTED], pass),
            )?
        } else {
            self.at_ingress((method, &path), (&key, &headers), &signer, &body, pass)?
        };
        self.last_install_heard = heard.as_ref().map(|answer| answer.status);
        let Some(answer) = heard else {
            return Ok(false);
        };
        if refused && front::done(&answer) {
            return Err(self.failed(format!(
                "POST {path}, a write of a key the app's policy does not let its person write (finding 183), went \
                 through: {}",
                String::from_utf8_lossy(&answer.body)
            )));
        }
        let through = if refused {
            front::said(&answer, "code").is_some_and(|code| code == NOT_PERMITTED)
        } else {
            front::done(&answer)
        };
        if !through {
            return Ok(false);
        }
        // A status that says the app is not yet adopted through its deploy is read again later, held until it changes.
        if let Install::Adopted(_, _, position) = is
            && front::number(&answer, "adopted_through").is_none_or(|through| through < position)
        {
            let version = front::said(&answer, "version");
            if let Some(pending) = self.pending.get_mut(at) {
                // An adoption's first read is a plain read of the status as it is, which may come before any node has
                // adopted the deploy (its deploy answered with its nodes not yet confirmed). Answered, it is no ask that
                // failed: its next read is the wait on the status's change (`?after=`, S-WORK-04), and that one is
                // the read's one ask (`SETUP_ASKS_EACH`).
                if pending.after.is_none() && version.is_some() {
                    pending.asks = pending.asks.saturating_sub(1);
                }
                pending.after = version;
            }
            return Ok(false);
        }
        let what = self.what_it_is(is);
        let a_tenant_too_many = matches!(is, Install::Tenant) && self.made.len() >= self.swarm.tenants;
        if !self.gone_through.insert(queued_under.clone())
            || !self.gone_through_as.insert(what.clone())
            || a_tenant_too_many
        {
            return Err(self.failed(format!(
                "the install path's {what} went through again under its key {queued_under}, after it had gone through"
            )));
        }
        self.installs_through = self.installs_through.saturating_add(1);
        self.pending.remove(at);
        self.made_by(is, &answer)?;
        Ok(true)
    }

    /// What a request of the install path that went through made, and what of the install path comes after it.
    fn made_by(&mut self, is: Install, answer: &temper_api::ApiAnswer) -> Result<(), Failure> {
        match is {
            Install::Tenant => {
                let (Some(tenant), Some(_)) = (front::said(answer, "tenant"), front::said(answer, "log")) else {
                    return Err(self.failed(format!("a made tenant's answer names no tenant or log: {answer:?}")));
                };
                let issuer = Issuer::drawn(self.swarm.seed, &format!("https://t{tenant}.example/site"), 1);
                self.made.push(Made {
                    tenant,
                    issuer,
                    apps: vec![],
                    person: None,
                });
                self.pending_install(Install::Issuer(self.made.len().saturating_sub(1)));
            }
            Install::Issuer(tenant) => {
                // The first tenant made installs a written schedule's own apps too.
                let more = if tenant == 0 { self.more_names.len() } else { 0 };
                let shape = self.shape;
                let apps =
                    (0..APP_NAMES.len().saturating_add(more)).filter(|app| *app != PAGER && shape.installs(*app));
                for app in apps {
                    self.pending_install(Install::App(tenant, app));
                }
                if let Some(ledger) = self.ledger_at {
                    self.pending_install(Install::App(tenant, ledger));
                }
                if shape.installs(PAGER) {
                    if self.first_pass_over {
                        self.pending_install(Install::App(tenant, PAGER));
                    } else {
                        self.pagers_after_the_first_pass.push(tenant);
                    }
                }
            }
            Install::App(tenant, app) => {
                let Some(id) = front::said(answer, "app") else {
                    return Err(self.failed(format!("a made app's answer names no app: {answer:?}")));
                };
                if let Some(made) = self.made.get_mut(tenant) {
                    made.apps.push((app, id));
                }
                self.pending_install(Install::Deploy(tenant, app));
            }
            Install::Deploy(tenant, app) => {
                let (Some(place), Some(fixture)) = (self.place_of(tenant, app)?, self.fixtures.get(app)) else {
                    return Ok(());
                };
                let Some(position) = front::number(answer, "position") else {
                    return Err(self.failed(format!("a deploy's answer names no position: {answer:?}")));
                };
                self.judge.served.push((place.control(), fixture.hash.clone()));
                self.pending_install(Install::Adopted(tenant, app, position));
            }
            Install::Adopted(tenant, app, _) => {
                let Some(place) = self.place_of(tenant, app)? else {
                    return Ok(());
                };
                let is_the_ledger = Some(app) == self.ledger_at;
                if let Some(more) = app.checked_sub(APP_NAMES.len()).filter(|_| !is_the_ledger) {
                    if let Some(installed) = self.more.get_mut(more) {
                        *installed = Some(place);
                    }
                    return Ok(());
                }
                let at = self.places.iter().position(|one| {
                    one.counter
                        .or(one.relay)
                        .or(one.pager)
                        .or(one.waits)
                        .or(one.keyed)
                        .or(one.teller)
                        .or(one.ledger)
                        .is_some_and(|known| known.tenant == place.tenant)
                });
                let at = at.unwrap_or_else(|| {
                    self.places.push(Tenant {
                        counter: None,
                        relay: None,
                        pager: None,
                        waits: None,
                        keyed: None,
                        teller: None,
                        ledger: None,
                    });
                    self.places.len().saturating_sub(1)
                });
                if let Some(installed) = self.places.get_mut(at) {
                    match app {
                        _ if is_the_ledger => installed.ledger = Some(place),
                        0 => installed.counter = Some(place),
                        PAGER => installed.pager = Some(place),
                        WAITS => installed.waits = Some(place),
                        KEYED => installed.keyed = Some(place),
                        TELLER => installed.teller = Some(place),
                        _ => installed.relay = Some(place),
                    }
                }
                self.pending_install(Install::Whom(tenant, app));
                self.pending_install(Install::AppKey(tenant, app));
            }
            Install::Whom(tenant, app) => {
                let Some(caller) = front::said(answer, "caller") else {
                    return Err(self.failed(format!("an authorize answer names no caller: {answer:?}")));
                };
                if let Some(made) = self.made.get_mut(tenant) {
                    made.person = Some(caller);
                }
                self.pending_install(Install::OwnKey(tenant, app));
                // Keyed's policy lets its person write the app's keys (keyed.qnt's `ChangesOfApp(AppWriteVaultKey)`, which
                // the kernel asks of every write but a person's of their own per-user key), so neither write the others'
                // policies refuse is refused there: its person writes the app's own key, the one its calls go out with,
                // and that goes through (`PersonsKey`). Every other app's policy refuses both.
                if app == KEYED {
                    self.pending_install(Install::PersonsKey(tenant));
                } else {
                    self.pending_install(Install::TheAppsKey(tenant, app));
                    self.pending_install(Install::AnothersKey(tenant, app));
                }
            }
            Install::OwnKey(..)
            | Install::TheAppsKey(..)
            | Install::AnothersKey(..)
            | Install::AppKey(..)
            | Install::PersonsKey(..) => {}
        }
        Ok(())
    }

    /// The place the kernel minted for this made tenant's app, read from the ids its answers named.
    fn place_of(&self, tenant: usize, app: usize) -> Result<Option<Place>, Failure> {
        let Some(made) = self.made.get(tenant) else {
            return Ok(None);
        };
        let Some((_, id)) = made.apps.iter().find(|(made, _)| *made == app) else {
            return Ok(None);
        };
        let Ok(tenant) = u128::from_str_radix(&made.tenant, 16) else {
            return Err(self.failed(format!("a made tenant's id {} is no hex", made.tenant)));
        };
        let Ok(app) = u128::from_str_radix(id, 16) else {
            return Err(self.failed(format!("a made app's id {id} is no hex")));
        };
        Ok(Some(Place { tenant, app }))
    }

    /// One request at the front of a node, by production's shell loop, under its key, its first try at a node the seed
    /// draws and each try signed by its caller then: sent again under the same key after a `503`, by the one client's
    /// rule for a write under a key (`client::Tries`), for as long as a node promises its caller of an ask. An answer
    /// that neither goes through, nor says admission is under way, nor says the node is unavailable ends the run, since
    /// the storm's own requests are well formed and under faults the API answers only 503. None is what a caller hears
    /// when no node took work in all that time.
    fn at_ingress(
        &mut self,
        (method, path): (&str, &str),
        (key, headers): (&str, &[(String, String)]),
        signer: &(Issuer, String, String),
        body: &str,
        pass: HeldPass,
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        self.at_ingress_refused_only_as((method, path), (key, headers), signer, body, (&[], pass))
    }

    /// The same, where a refusal with one of these codes is an answer the request may get, and any other still ends the
    /// run.
    fn at_ingress_refused_only_as(
        &mut self,
        (method, path): (&str, &str),
        (key, headers): (&str, &[(String, String)]),
        signer: &(Issuer, String, String),
        body: &str,
        (refusals, pass): (&[&str], HeldPass),
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        self.at_ingress_as((method, path), (key, headers), signer, body, (refusals, Some(pass)))
            .map(|(_, heard)| heard)
    }

    /// The same, with the number of the caller that asked it, which names its shell's asks (`Heard::front_request`).
    fn at_ingress_as(
        &mut self,
        (method, path): (&str, &str),
        (key, headers): (&str, &[(String, String)]),
        (issuer, audience, subject): &(Issuer, String, String),
        body: &str,
        (refusals, pass): (&[&str], Option<HeldPass>),
    ) -> Result<(u64, Option<temper_api::ApiAnswer>), Failure> {
        let first = self
            .swarm
            .nodes
            .get(self.draw.choose(self.swarm.nodes.len().max(1)))
            .copied()
            .map_or(To::Any, To::Prefer);
        let signer = Signer {
            issuer: issuer.clone(),
            audience: audience.clone(),
            subject: subject.clone(),
            program: None,
        };
        let (caller, heard) =
            self.at_the_front_by(first, (method, path), (key, headers), (Some(&signer), pass), body)?;
        if let Some(answer) = heard.as_ref()
            && !front::done(answer)
            && !front::under_way(answer)
            && !front::unavailable(answer)
            && !front::said(answer, "code").is_some_and(|code| refusals.contains(&code.as_str()))
        {
            return Err(self.failed(format!(
                "{method} {path} was refused: {} {}",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            )));
        }
        Ok((caller, heard))
    }

    /// One request at a node's front, by production's shell loop, a POST under its key: its first try at the node `first`
    /// names if that node takes work, each try signed by its caller then, if it has one, and sent again under the same key
    /// after a `503`, by the one client's rule for a write under a key (`client::Tries`), for as long as a node promises
    /// its caller of an ask. What it gives is the last try's answer, whatever it says, or none if no node took work in
    /// all that time. Every other request in flight at the fronts goes on meanwhile.
    /// It gives the number of the caller that asked it too, which names its shell's asks (`Heard::front_request`).
    fn at_the_front_by(
        &mut self,
        first: To,
        (method, path): (&str, &str),
        (key, headers): (&str, &[(String, String)]),
        (signer, pass): (Option<&Signer>, Option<HeldPass>),
        body: &str,
    ) -> Result<(u64, Option<temper_api::ApiAnswer>), Failure> {
        let caller = self.a_caller(first, None, ((method, path), key, signer, body), (headers, pass));
        Ok((caller, self.until_over(caller)?))
    }

    /// A caller at the fronts, its tries begun now: its number, by which `drive` says it is over.
    fn a_caller(
        &mut self,
        first: To,
        moves: Option<&str>,
        ((method, path), key, signer, body): ((&str, &str), &str, Option<&Signer>, &str),
        (headers, pass): (&[(String, String)], Option<HeldPass>),
    ) -> u64 {
        let (method, path) = (method.to_owned(), path.to_owned());
        let (key, signer, body) = (key.to_owned(), signer.cloned(), body.to_owned());
        let headers = headers.to_vec();
        let request = Box::new(move |now_ms: u64| {
            let credential = signer.as_ref().map(|signer| signer.signed(now_ms));
            let mut request = front::request(&method, &path, &key, credential.as_deref(), &body);
            request.headers.extend(headers.iter().cloned());
            request
        });
        let now_ms = self.sim.world().elapsed_ms();
        self.front.begin_tries(first, moves, request, (now_ms, pass))
    }

    /// A reader at the fronts, its tries begun now: a GET of this path under this person's credential, which takes no
    /// key, since a read changes nothing. Its number, by which `drive` says it is over.
    fn a_reader(&mut self, first: To, path: &str, signer: &Signer) -> u64 {
        let (path, signer) = (path.to_owned(), signer.clone());
        let request = Box::new(move |now_ms: u64| front::get(&path, Some(&signer.signed(now_ms))));
        let now_ms = self.sim.world().elapsed_ms();
        self.front.begin_tries(first, None, request, (now_ms, None))
    }

    /// The pager's destination, keeper.declared.example, does these from now on for this path under its prefix, one for
    /// each request, the last for ever after ([`Outside::turns`]): a written schedule's script of how it answers.
    pub fn keeper_does(&self, path: &str, turns: Vec<Turn>) {
        let (_, [a, b, c, d]) = KEEPER;
        let address = IpAddr::V4(Ipv4Addr::new(a, b, c, d));
        self.outside.turns(address, &format!("/v1/{path}"), turns);
    }

    /// One caller's request at the fronts, each try made by `request` at that moment of the run's clock, its first at the
    /// node `first` names, driven until it is over: its last try's answer, or none. For callers_across.rs, whose
    /// callers sign and name what the storm's own don't.
    pub fn at_a_front(
        &mut self,
        first: To,
        moves: Option<&str>,
        request: Box<dyn Fn(u64) -> temper_api::ApiRequest>,
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        let now_ms = self.sim.world().elapsed_ms();
        let caller = self.front.begin_tries(first, moves, request, (now_ms, None));
        self.until_over(caller)
    }

    /// The run driven until this caller is over: its last try's answer.
    fn until_over(&mut self, caller: u64) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        let mut answer = None;
        while answer.is_none() {
            for over in self.drive()?.0 {
                if over.caller != caller {
                    return Err(self.unawaited(&over));
                }
                answer = Some(over.answer);
            }
        }
        Ok(answer.flatten())
    }

    /// One turn of the fronts (`Front::drive`): every request in flight goes on, and each of the storm's moves begun and
    /// left in flight (`begin`) whose caller is over is held to what its shell heard (`the_callers`). Which other
    /// callers are over, and whether the run took a transition.
    fn drive(&mut self) -> Result<(Vec<front::Over>, bool), Failure> {
        let driven = self.front.drive((&mut self.sim, &mut self.judge))?;
        let mut rest = vec![];
        for over in driven.over {
            match self.flying.iter().position(|(caller, ..)| *caller == over.caller) {
                Some(at) => {
                    let (caller, request, to) = self.flying.remove(at);
                    self.the_callers(&request, (caller, to), over.answer.as_ref())?;
                }
                None => rest.push(over),
            }
        }
        Ok((rest, driven.stepped))
    }

    /// A caller is over that no one waits on: every caller is awaited by whoever began it, or held to what its shell
    /// heard once it is over (`drive`).
    fn unawaited(&self, over: &front::Over) -> Failure {
        self.failed(format!(
            "the front's caller {} is over with no one waiting on it",
            over.caller
        ))
    }

    /// One turn of the fronts (`drive`), for a written schedule that watches what the requests it left in flight
    /// (`begin`) meet: every request in flight goes on, and the run takes a step if one is due. How many are still in
    /// flight.
    pub fn a_turn(&mut self) -> Result<usize, Failure> {
        if let Some(over) = self.drive()?.0.first() {
            return Err(self.unawaited(over));
        }
        Ok(self.front.in_flight())
    }

    /// Every request in flight at the fronts, driven to its end, with nothing new begun.
    pub fn drain(&mut self) -> Result<(), Failure> {
        while self.front.in_flight() > 0 {
            if let Some(over) = self.drive()?.0.first() {
                return Err(self.unawaited(over));
            }
        }
        Ok(())
    }

    /// A GET of this record of this place, by its first person or an agent acting for them (`agent`), with these headers
    /// too, as a reader in a caller's trace carries its traceparent (scenarios/one_trace): its last try's answer, or none.
    pub fn read_with(
        &mut self,
        asked: (Place, &str, &str),
        agent: bool,
        headers: &[(String, String)],
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        self.read_at(To::Any, asked, agent, headers)
    }

    /// [`Self::read_with`], its first try at this node's front, as a scenario that warms a node asks it there.
    pub fn read_at(
        &mut self,
        first: To,
        (place, set, record): (Place, &str, &str),
        agent: bool,
        headers: &[(String, String)],
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        let Some((app, made)) = self.front_of(place) else {
            return Err(self.failed(format!("{set} {record} is of no app the install path made")));
        };
        let (path, headers) = (format!("/apps/{app}/tdata/{set}('{record}')"), headers.to_vec());
        let signer = Signer {
            issuer: made.issuer.clone(),
            audience: AUDIENCE.to_owned(),
            subject: person_of(0, &made.tenant),
            program: agent.then(|| format!("agent-of-{}", made.tenant)),
        };
        let request = Box::new(move |now_ms: u64| {
            let mut request = front::get(&path, Some(&signer.signed(now_ms)));
            request.headers.extend(headers.iter().cloned());
            request
        });
        self.at_a_front(first, None, request)
    }

    /// Where a made tenant's app is asked at the front, from the ids the API named them by, and the issuer bound to that
    /// tenant, which signs its people in: none for a place no install made.
    fn front_of(&self, place: Place) -> Option<(String, &Made)> {
        let hex = |id: &str| u128::from_str_radix(id, 16).ok();
        let made = self.made.iter().find(|made| hex(&made.tenant) == Some(place.tenant))?;
        let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
        Some((app.1.clone(), made))
    }

    /// The run stops here, on this.
    fn failed(&self, message: String) -> Failure {
        let world = self.sim.world();
        Failure {
            seed: self.swarm.seed,
            transition: world.transition(),
            message,
            trace: self.sim.trace_hash(),
        }
    }

    /// A caller's key of its own.
    fn a_key(&mut self) -> String {
        self.asked = self.asked.saturating_add(1);
        format!("storm-{}", self.asked)
    }

    /// A caller's request, by the one client, its first try at this node's front, kept with how its last try ended.
    pub fn ask(&mut self, to: To, request: &Request) -> Result<Asked, Failure> {
        self.ask_with(to, request, &[])
    }

    /// As [`Self::ask`], each try carrying these headers too, as a request in a caller's trace carries its traceparent
    /// (scenarios/one_trace).
    pub fn ask_with(&mut self, to: To, request: &Request, headers: &[(String, String)]) -> Result<Asked, Failure> {
        let (path, key, signer, body) = self.at_its_front(request)?;
        let caller = self.a_caller(
            to,
            Some(&request.actor),
            (("POST", &path), &key, signer.as_ref(), &body),
            (headers, None),
        );
        let answer = self.until_over(caller)?;
        self.the_callers(request, (caller, to), answer.as_ref())
    }

    /// A caller's request, begun at the front and left in flight, its first try at this node's front: what its caller
    /// was told is held to what its shell heard once it is over (`drive`), as `ask` holds it.
    pub fn begin(&mut self, to: To, request: &Request) -> Result<(), Failure> {
        let (path, key, signer, body) = self.at_its_front(request)?;
        let caller = self.a_caller(
            to,
            Some(&request.actor),
            (("POST", &path), &key, signer.as_ref(), &body),
            (&[], None),
        );
        self.flying.push((caller, request.clone(), to));
        Ok(())
    }

    /// What a caller's request is at a node's front: its path, its key, who signs it, and its body. A caller's move goes
    /// in at a node's front, as its own HTTP request, and production's shell asks its record's actor through that node's
    /// request handler: nothing of the suite's calls the kernel past the shell.
    fn at_its_front(&mut self, request: &Request) -> Result<(String, String, Option<Signer>, String), Failure> {
        if !self.judge.actors.contains(&request.actor) {
            self.judge.actors.push(request.actor.clone());
        }
        if !self.callers.contains(&request.actor) {
            self.callers.push(request.actor.clone());
        }
        let Some(asked) = move_of(&request.body) else {
            return Err(self.failed(format!("the storm's request of {} is no move", request.actor)));
        };
        // A move asked again under its key, as the quiet phase asks one from what the kernel heard (whose principal is
        // the request handler's, not the storm's), is asked by whoever first asked it under that key, or it would be another request
        // under the same key.
        let person = *self
            .asked_as
            .entry(asked.key.clone())
            .or_insert_with(|| apps::person_in(&asked.principal));
        // Its record's app is the installed one whose actors its runtime name is among; its record and type are the
        // move's own.
        let place = self
            .places
            .iter()
            .flat_map(|tenant| {
                [
                    tenant.counter,
                    tenant.relay,
                    tenant.pager,
                    tenant.waits,
                    tenant.keyed,
                    tenant.teller,
                    tenant.ledger,
                ]
            })
            .chain(self.more.iter().copied())
            .flatten()
            .find(|place| request.actor.starts_with(&place.actor("")));
        let Some((app, made)) = place.and_then(|place| self.front_of(place)) else {
            return Err(self.failed(format!("{} is of no app the install path made", request.actor)));
        };
        let path = apps::move_path(&app, asked.set.as_str(), asked.record.as_str(), asked.action.as_str());
        let Some(body) = apps::json_of(&asked.input) else {
            return Err(self.failed(format!("{}'s move has an input no request's body holds", request.actor)));
        };
        // Who asks, as the request handler will verify them: a person by a credential its tenant's issuer signs, an agent for one by
        // the same given to a program, and no one by none.
        let subject = person_of(person, &made.tenant);
        let signer = Signer {
            issuer: made.issuer.clone(),
            audience: AUDIENCE.to_owned(),
            subject,
            program: None,
        };
        let signer = match asked.principal.kind() {
            CallerKind::Person => Some(signer),
            CallerKind::AgentForPerson => Some(Signer {
                program: Some(format!("agent-of-{}", made.tenant)),
                ..signer
            }),
            CallerKind::App | CallerKind::Anonymous | CallerKind::Platform | CallerKind::Hook => None,
        };
        Ok((path, asked.key, signer, body))
    }

    /// The shell's asks of this request's record for this caller, which are the caller's move as the kernel heard it:
    /// they are the storm's own asks, which the quiet phase asks again by this request, under its key, if none was
    /// answered.
    /// What the caller was told is the front's answer: a 503, or no answer at all, told it nothing of its move, whatever
    /// the shell heard of it, so the storm holds that move unanswered, and its quiet phase asks it again. Any other answer
    /// is held to what the shell heard last of the move: a 200 is a receipt at the position the kernel committed it at, a
    /// receipt the kernel gave is told as one, and an outcome the kernel could not tell yet is told only as a 503, so a
    /// front that tells its caller other than its kernel said fails.
    fn the_callers(
        &mut self,
        request: &Request,
        (caller, to): (u64, To),
        answer: Option<&temper_api::ApiAnswer>,
    ) -> Result<Asked, Failure> {
        let told = answer.is_some_and(|answer| !front::unavailable(answer));
        let keyed = Asks::of(&request.body) == Asks::UnderItsKey;
        if !told && keyed {
            self.told_nothing.push((to, request.clone()));
        }
        // Its writes only: an ask about a move (`AskedMove`) changes nothing, and its reply is no write's, so a front that
        // asks whether a move it refuses repeats a committed key, and hears that it does not, has written nothing.
        let its_own = |heard: &Heard| {
            heard.front_request == Some(caller) && heard.actor == request.actor && heard.is != Asks::Nothing
        };
        if let Some(reach) = self.reach.as_mut().filter(|_| keyed) {
            reach.writes = reach.writes.saturating_add(1);
            reach.reached = reach
                .reached
                .saturating_add(u64::from(self.judge.heard.iter().any(its_own)));
            let committed = answer.is_some_and(|answer| told && front::done(answer));
            reach.committed = reach.committed.saturating_add(u64::from(committed));
            let made = move_of(&request.body).is_some_and(|asked| reach.make_keys.contains(&asked.key));
            reach.makes_committed = reach.makes_committed.saturating_add(u64::from(committed && made));
        }
        if let Some(answer) = answer.filter(|_| told) {
            let last = self.judge.heard.iter().rev().find(|heard| its_own(heard));
            let outcome = last.and_then(|heard| {
                let (actor, ended) = heard.ended.as_ref()?.call_ended()?;
                Some(write_outcome(actor, heard.is, ended))
            });
            let committed_at = match &outcome {
                Some(WriteOutcome::Committed { receipt }) => Some(receipt.position),
                _ => None,
            };
            // A kernel that could not tell yet is told as one (a 503), never as any other answer (S-COMMIT-02): an outcome
            // it named unknown, or a last ask the shell heard no end of, its own bound having run out.
            let unknown = matches!(outcome, Some(WriteOutcome::Unknown { .. }))
                || last.is_some_and(|heard| heard.ended.is_none());
            let told_at = front::done(answer).then(|| position_told(answer));
            if unknown || told_at != committed_at.map(Some) {
                return Err(self.failed(format!(
                    "{}'s move was told {} {} by the front, where its shell heard {}",
                    request.actor,
                    answer.status,
                    String::from_utf8_lossy(&answer.body),
                    if unknown {
                        "that the kernel could not tell yet".to_owned()
                    } else {
                        committed_at.map_or_else(|| "no receipt".to_owned(), |at| format!("a receipt at {at}"))
                    }
                )));
            }
            if committed_at.is_some() {
                self.committed_on.insert(request.actor.clone());
                match self.status_after(request) {
                    Some(Some(status)) => drop(self.heard_status.insert(request.actor.clone(), status)),
                    Some(None) => {}
                    None => drop(self.heard_status.remove(&request.actor)),
                }
            } else if matches!(
                outcome,
                Some(WriteOutcome::Refused {
                    reason: RefusedFor::WrongStatus | RefusedFor::NoSuchRecord,
                    ..
                })
            ) {
                // A refusal for its status, or for no such record, says the status kept is not the record's now.
                self.heard_status.remove(&request.actor);
            }
        }
        let mut ended = None;
        let own: Vec<usize> = (0..self.judge.heard.len())
            .filter(|at| self.judge.heard.get(*at).is_some_and(its_own))
            .collect();
        for at in own {
            ended = self.judge.heard.get(at).and_then(|heard| heard.ended.clone());
            self.judge.by_a_shell.retain(|shell| *shell != at);
            if !told {
                self.judge.told_nothing.push(at);
            }
        }
        Ok(Asked {
            ended: if told { ended } else { None },
            told: answer.filter(|_| told).map(|answer| answer.status),
        })
    }

    /// Callers' requests begun at once, each one try at exactly its node's front, and the run driven until every one is
    /// over: what each caller was told, held to what its shell heard (`the_callers`), in their order.
    pub fn together(&mut self, sent: &[(u64, Request)]) -> Result<Vec<Asked>, Failure> {
        let mut callers = vec![];
        for (node, request) in sent {
            let (path, key, signer, body) = self.at_its_front(request)?;
            let credential = signer.map(|signer| signer.signed(self.sim.world().elapsed_ms()));
            let http = front::post(&path, &key, credential.as_deref(), &body);
            callers.push(self.front.once_at(*node, Some(&request.actor), http));
        }
        let mut answers: Vec<Option<Option<temper_api::ApiAnswer>>> = vec![None; callers.len()];
        while answers.iter().any(Option::is_none) {
            for over in self.drive()?.0 {
                let Some(at) = callers.iter().position(|caller| *caller == over.caller) else {
                    return Err(self.unawaited(&over));
                };
                if let Some(answer) = answers.get_mut(at) {
                    *answer = Some(over.answer);
                }
            }
        }
        let mut told = vec![];
        for (((node, request), caller), answer) in sent.iter().zip(callers).zip(answers) {
            told.push(self.the_callers(request, (caller, To::Prefer(*node)), answer.flatten().as_ref())?);
        }
        Ok(told)
    }

    /// One step a schedule names.
    pub fn apply(&mut self, step: Step) -> Result<(), Failure> {
        self.sim.apply(step, &mut self.judge)
    }

    /// A written schedule's request at exactly this node's front, once: production's shell asks its record's actor
    /// through that node's request handler and answers when its own bound runs out, and the schedule's race happens in that
    /// window, as a user's client sees it (the lead, 12 November: no request skips the shell, a schedule's included). A
    /// schedule that means to hear its end asks it again under its key.
    pub fn send_now(&mut self, node: u64, request: &Request) -> Result<(), Failure> {
        let (path, key, signer, body) = self.at_its_front(request)?;
        let credential = signer.map(|signer| signer.signed(self.sim.world().elapsed_ms()));
        let http = front::post(&path, &key, credential.as_deref(), &body);
        let caller = self.front.once_at(node, Some(&request.actor), http);
        let answer = self.until_over(caller)?;
        self.the_callers(request, (caller, To::Prefer(node)), answer.as_ref())?;
        Ok(())
    }

    /// As [`Self::send_now`], but begun and left in flight, as [`Self::begin`] leaves a caller's: what its caller was told
    /// is held to what its shell heard once it is over (`drive`).
    pub fn begin_once(&mut self, node: u64, request: &Request) -> Result<(), Failure> {
        let (path, key, signer, body) = self.at_its_front(request)?;
        let credential = signer.map(|signer| signer.signed(self.sim.world().elapsed_ms()));
        let http = front::post(&path, &key, credential.as_deref(), &body);
        let caller = self.front.once_at(node, Some(&request.actor), http);
        self.flying.push((caller, request.clone(), To::Prefer(node)));
        Ok(())
    }

    /// A written schedule's request at exactly this node's front, once, with no try after it whatever it hears, as
    /// `send_now` sends a move: its answer, or none, so what answers is that node's shell.
    pub fn once_at_a_front(
        &mut self,
        node: u64,
        request: temper_api::ApiRequest,
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        let caller = self.front.once_at(node, None, request);
        self.until_over(caller)
    }

    /// One step of those `allowed` that moves work along, if there is one, with the seed's faults drawn after it while the
    /// run's faults are on, as `Sim::drive` draws them: a schedule holds back one kind of step this way and nothing else.
    /// Returns whether it took one.
    pub fn drive_one(&mut self, allowed: impl Fn(&Step) -> bool) -> Result<bool, Failure> {
        let before = self.sim.world().transition();
        self.sim
            .drive(&mut self.judge, allowed, |world| world.transition() > before)
    }

    /// What an observer sees now, as the invariants see it after each step, read by `look`.
    pub fn observed<T>(&self, look: impl FnOnce(&Observed<'_>) -> T) -> T {
        let world = self.sim.world();
        let judge = &self.judge;
        let seen = Observed::of(
            &world,
            (&judge.heard, &judge.asking, (&judge.runs, &judge.control_commits)),
            &judge.actors,
            (&judge.apps, &judge.served),
        );
        look(&seen)
    }

    /// This many steps of the seed's own schedule, its faults among them.
    pub fn steps(&mut self, steps: usize) -> Result<(), Failure> {
        // With requests in flight, each transition is one turn of the fronts, so their shells go on as the run does.
        let mut taken = 0;
        while taken < steps && self.front.in_flight() > 0 {
            let (rest, stepped) = self.drive()?;
            if let Some(over) = rest.first() {
                return Err(self.unawaited(over));
            }
            taken = taken.saturating_add(usize::from(stepped));
        }
        self.sim.run_for(steps.saturating_sub(taken), &mut self.judge)
    }

    /// Each keyed ask a caller made at a node's request handler whose last try ended with no answer, or with one that stopped
    /// before its key was looked up: it may have run, or nothing was heard of it (DST findings 185); and each storm
    /// move's ask whose caller the front told nothing (`told_nothing`). A node's shell's ask for a request at its front
    /// is its caller's request's, which that caller sends again under its key (`install_the_first`). Of a storm that
    /// asks again in its quiet phase (`Storm::asks_again_in_the_quiet`), also each keyed move at a node's front whose
    /// caller the front told nothing and that none of these asks under its key on its actor already: one whose shell
    /// never reached its record left no ask of its own. Each by where it was sent, its request, what it asks, and
    /// whether its shell never asked its record (true only for those last moves), which is when a front's refusal of its
    /// repeat ends it (quiet.rs).
    #[must_use]
    pub fn open(&self) -> Vec<(To, Request, Asks, bool)> {
        let (by_a_shell, told_nothing) = (&self.judge.by_a_shell, &self.judge.told_nothing);
        let open = self.judge.heard.iter().enumerate().filter(|(at, heard)| {
            heard.is == Asks::UnderItsKey
                && (!heard.answered() || stopped_before_its_key(heard) || told_nothing.contains(at))
                && !by_a_shell.contains(at)
        });
        let mut open: Vec<(To, Request, Asks, bool)> = open
            .map(|(_, heard)| (heard.to, heard.request(), heard.is, false))
            .collect();
        if self.shape.asks_again_in_the_quiet {
            for (to, request) in &self.told_nothing {
                let key = move_of(&request.body).map(|asked| asked.key);
                let asked_already = open.iter().any(|(_, other, _, _)| {
                    other.actor == request.actor && move_of(&other.body).map(|asked| asked.key) == key
                });
                if !asked_already {
                    open.push((*to, request.clone(), Asks::of(&request.body), true));
                }
            }
        }
        open
    }

    /// The first request of the install path not yet gone through, sent again under its key, once: whether it went
    /// through, or none is left. Its caller asks again by its request, as an operator does.
    pub fn install_the_first(&mut self) -> Result<bool, Failure> {
        if self.pending.is_empty() {
            return Ok(true);
        }
        self.install(0)
    }

    /// How many requests of the install path have not yet gone through.
    #[must_use]
    pub const fn installs_pending(&self) -> usize {
        self.pending.len()
    }

    /// What a request of the install path is: its kind, tenant and app, and for a tenant's making, the made number the
    /// next one gives, since each of the run's tenants is made by a request of the same kind.
    fn what_it_is(&self, is: Install) -> String {
        match is {
            Install::Tenant => format!("Tenant({})", self.made.len()),
            Install::Adopted(tenant, app, _) => format!("Adopted({tenant}, {app})"),
            other => format!("{other:?}"),
        }
    }

    /// The first request of the install path not yet gone through, as the quiet phase names one that had not: what it
    /// is, the key it was queued under, and how many are pending in all.
    #[must_use]
    pub fn the_first_pending(&self) -> String {
        match self.pending.first() {
            Some(Pending { is, key, .. }) => format!(
                "{} under its key {key}, of {} pending",
                self.what_it_is(*is),
                self.pending.len()
            ),
            None => "none pending".to_owned(),
        }
    }

    /// How many requests the install path can hold in all, each going through once: for each of the run's tenants, one
    /// of each kind of its own, and one of each app's kind for each app it can make. A run that waits on more has
    /// requests that kept coming back.
    #[must_use]
    pub fn install_tree_holds(&self) -> usize {
        let (of_apps, of_its_own): (Vec<Install>, Vec<Install>) =
            Install::every_kind().into_iter().partition(|kind| kind.of_an_app());
        let apps = self.shape.installed().saturating_add(self.more_names.len());
        let of_a_tenant = of_its_own.len().saturating_add(apps.saturating_mul(of_apps.len()));
        self.swarm.tenants.saturating_mul(of_a_tenant)
    }

    /// A keyed write this actor's app takes, under a key of its own: its own rules may refuse it, which is an answer.
    pub fn a_write(&mut self, actor: &str) -> Option<Request> {
        self.asked = self.asked.saturating_add(1);
        let key = format!("storm-{}", self.asked);
        let (place, set, record) = self
            .written
            .iter()
            .find(|(name, _)| name == actor)
            .map(|(_, at)| at.clone())?;
        let (action, input) = if set == COUNTER_SET {
            ("bump", vec![("amount".to_owned(), apps::int(1))])
        } else if set == WAIT_SET {
            // A wait's poke, which its own statuses may refuse: an answer all the same.
            ("poke", vec![])
        } else if set == JOB_SET {
            // A job's ask again, which its own statuses refuse once it was asked, and which runs its module if its first
            // ask never committed: an answer all the same.
            ("ask", job_ask(&record))
        } else if set == TELL_SET {
            // A tell's own ask again, which its record refuses once it was told, and which asks its four effects if its
            // first ask never committed: an answer all the same.
            ("tell", vec![("path".to_owned(), apps::text(&format!("tell/{record}")))])
        } else if set == ENTRY_SET {
            // An entry's amend, which its policy refuses once it is posted: an answer all the same.
            ("amend", vec![])
        } else if set == RUNNER_SET {
            // A runner's landing, which its guard refuses to a request: an answer all the same, from its own actor. An
            // action of another set is refused at the front before any actor decides it.
            ("run_landed", vec![])
        } else {
            ("open_desk", vec![])
        };
        let principal = apps::caller(place.tenant, CallerKind::Person);
        apps::a_move(place, (set.as_str(), record.as_str()), (action, input), principal, &key).ok()
    }

    /// Each actor one of the storm's callers has asked of at a node's request handler, each of which decides a write once the
    /// faults stop (quiet.rs). A node's shell's asks for a request at its front are its caller's request's, which goes
    /// through once the faults stop (`install_the_first`).
    #[must_use]
    pub fn actors(&self) -> &[String] {
        &self.callers
    }

    /// The storm itself (decision 207, as temperd's own storm): its setup, the install path alone with the seed's faults
    /// held, the outside world's among them, until it has all gone through, and then, the faults begun, each of the
    /// seed's steps, one draw at a time, under them. The storm's workload draws come only after the faults begin. The
    /// install path asked under faults is the installs storm's (`INSTALLS`), which has no setup before its faults: its
    /// start's own pass at the path and its install and deploy steps are under them from the run's first step.
    pub fn storm(&mut self) -> Result<(), Failure> {
        // The installs storm's install path is its subject, under its faults since the run's first step.
        if !self.shape.sets_up_under_its_faults {
            self.set_up_before_the_faults()?;
            self.sim.begin_faults().map_err(|why| self.failed(why))?;
        }
        self.across.begin();
        // What each invariant had judged as the faults began, so the storm can say what each judged under them.
        let as_the_faults_began = self.judge.judged_now();
        self.a_runner_names_another_tenants_desk()?;
        if self.shape.asks_again_in_the_quiet {
            self.reach = Some(Reach {
                steps_back: self.shape.steps_a_new_holder_back,
                ..Reach::default()
            });
        }
        for _ in 0..self.swarm.steps {
            self.a_step()?;
            if self.shape.steps_a_new_holder_back {
                self.after_a_takeover()?;
            }
        }
        eprintln!("note: seed {} callers across: {}", self.swarm.seed, self.across.said());
        // How many of its moves, its setup's among them, the storm drew by a record's heard status, by record type:
        // one line on stderr, which `temper-v2 dst` reads past as a note, and which the trace holds nothing of.
        eprintln!(
            "note: seed {} storm: moves drawn among those their record's heard status takes, by type: {:?}",
            self.swarm.seed, self.by_status
        );
        // What is still in flight goes on to its end, under the faults, before anything looks at the run as the storm
        // left it.
        self.drain()?;
        // How far a storm that asks again in its quiet phase reached under its faults: one line on stderr, which
        // `temper-v2 dst` reads past as a note, and which the trace holds nothing of (the reach floors read it).
        if let Some(reach) = self.reach.take() {
            eprintln!("note: seed {} reach: {}", self.swarm.seed, reach.summary());
        }
        // What each invariant judged from the faults' beginning to here, the storm's end, not the setup's work before
        // them nor the quiet phase's after: one line each on stderr, read past as a note (the reach floors read it).
        for said in self.judge.judged_since(&as_the_faults_began) {
            eprintln!("note: seed {} judged under faults: {said}", self.swarm.seed);
        }
        Ok(())
    }

    /// The storm's setup, before any fault (decision 207): the install path alone, with the seed's faults held, asked
    /// until it has all gone through the front, with nothing of the storm's own mix among it, each request asked at most
    /// `SETUP_ASKS_EACH` times in all, the start's own pass (`found`) among them. With the faults held a request that has
    /// not gone through in that many asks is a defect, so the setup fails the seed as a setup that failed, naming that
    /// request and its key. After an ask that did not go through, one of the scheduler's own steps passes before the
    /// next, so the nodes' own work goes on.
    fn set_up_before_the_faults(&mut self) -> Result<(), Failure> {
        let mut most = usize::from(self.install_requests > 0);
        while let Some(Pending { is, key, asks, .. }) = self.pending.first().cloned() {
            if asks >= SETUP_ASKS_EACH {
                return Err(self.failed(format!(
                    "the setup failed, with the seed's faults held: seed {}'s install path asked {} under its key {key} \
                     {asks} times, the start's own pass among them, and it did not go through, the last answered {}; \
                     {} requests of the path still to go",
                    self.swarm.seed,
                    self.what_it_is(is),
                    self.last_install_heard
                        .map_or_else(|| "nothing".to_owned(), |status| status.to_string()),
                    self.pending.len()
                )));
            }
            most = most.max(asks.saturating_add(1));
            let through = self.installs_through;
            self.install_next(|_| true)?;
            if self.installs_through == through {
                self.steps(1)?;
            }
        }
        // How many of the install path's requests the setup asked, and the most any one was asked, with the faults
        // held: one line on stderr, which `temper-v2 dst` reads past as a note, and which the trace holds nothing of.
        eprintln!(
            "note: seed {} setup with its faults held: {} requests of the install path asked, {} through, at most {} \
             asks of one, the start's own pass among them",
            self.swarm.seed, self.install_requests, self.installs_through, most
        );
        self.drain()
    }

    /// As the faults begin, before the storm's first step, on a storm of two tenants' relays or more: the first tenant's
    /// maker opens a desk on its relay, and the second's sends a run of one of its runners naming that desk by its whole
    /// runtime name, as a caller may give an id that holds another tenant's name (S-TENANT-07). So every such seed
    /// carries one tenant's text into another's actors by a request, a path no_tenant_crossed judges (inv_tenant.rs),
    /// where the storm's own runners name another tenant's desk only now and then. The runtime holds what the second
    /// names under its own scope, so nothing of the first's changes; a runtime that resolved it under the first's would
    /// take a message from outside its tenant into the first's desk. They are storm requests, so they go out under the
    /// faults (decision 207: only the install path's go out while the faults are held), and the quiet phase asks again
    /// either one whose caller was told nothing, as it does the steps'. Its answers are held as the storm's are, and it
    /// draws on no stream.
    fn a_runner_names_another_tenants_desk(&mut self) -> Result<(), Failure> {
        let relays: Vec<Place> = self.places.iter().filter_map(|tenant| tenant.relay).collect();
        let (Some(&first), Some(&second)) = (relays.first(), relays.get(1)) else {
            return Ok(());
        };
        let desk = first.record(DESK_SET, "r0");
        let desk = apps::id(DESK_SET, &desk)
            .ok_or_else(|| self.failed(format!("the setup's ask across tenants: {desk} is no id of a desk")))?;
        let asks = [
            (first, (DESK_SET, "r0"), ("open_desk", vec![])),
            (
                second,
                (RUNNER_SET, "r0"),
                ("send_run", vec![("desk".to_owned(), desk)]),
            ),
        ];
        for (place, (set, record), (action, input)) in asks {
            let key = self.a_key();
            let principal = apps::caller_as(place.tenant, CallerKind::Person, 0);
            let request = apps::a_move(place, (set, record), (action, input), principal, &key)
                .map_err(|why| self.failed(format!("the setup's ask across tenants: {why}")))?;
            self.wrote(&request.actor, (place, set, record));
            drop(self.ask(To::Any, &request)?);
        }
        self.drain()
    }

    /// One step of the storm, of the kind its mix draws.
    fn a_step(&mut self) -> Result<(), Failure> {
        match self.swarm.kind(&mut self.draw) {
            Kind::Request => {
                let request = self.a_request();
                let nodes = self
                    .sim
                    .world()
                    .nodes()
                    .iter()
                    .map(temper_sim::NodeView::id)
                    .collect::<Vec<_>>();
                let to = nodes
                    .get(self.draw.choose(nodes.len().max(1)))
                    .map_or(To::Any, |node| To::Prefer(*node));
                match &request {
                    // A seed's callers that ask one at a time wait for each answer, as the storm always asked.
                    Some(request) if self.swarm.flying == 1 => drop(self.ask(to, request)?),
                    // Others ask at once, each request left in flight, until as many are as the seed draws: then the run
                    // goes on until one is over.
                    Some(request) => {
                        self.begin(to, request)?;
                        while self.front.in_flight() >= self.swarm.flying {
                            if let Some(over) = self.drive()?.0.first() {
                                return Err(self.unawaited(over));
                            }
                        }
                    }
                    None => {}
                }
                // Now and then a caller asks across what it may, from this request's move (callers_across.rs).
                if let Some(request) = &request {
                    super::callers_across::now_and_then(self, request)?;
                }
            }
            Kind::Schedule => self.steps(1)?,
            Kind::Install => self.install_next(|is| !matches!(is, Install::Deploy(..) | Install::Adopted(..)))?,
            Kind::Deploy => self.install_next(|is| matches!(is, Install::Deploy(..) | Install::Adopted(..)))?,
            Kind::Grant => self.a_grant()?,
            Kind::Read => self.a_read()?,
            Kind::KeyAgain => self.a_key_again()?,
            Kind::Make => self.a_make()?,
            Kind::Time => self.time_passes()?,
        }
        Ok(())
    }

    /// After a step of a storm that steps a new holder's clock back (`Storm::steps_a_new_holder_back`): each of the
    /// storm's counter records whose owner record names a later epoch than when the storm last looked, at a holder, was
    /// taken over meanwhile, and one in `STEPPED_BACK_ONE_IN` of those is followed, in order, by S-COMMIT-01's race at
    /// its new holder (`a_new_holders_clock_steps_back`). The first epoch the storm sees of a record is its first claim,
    /// not a takeover.
    fn after_a_takeover(&mut self) -> Result<(), Failure> {
        let mut taken = vec![];
        {
            let world = self.sim.world();
            for (actor, (_, set, _)) in &self.written {
                if set != COUNTER_SET {
                    continue;
                }
                let Some((Some(holder), epoch)) = world.owner(actor) else {
                    continue;
                };
                if self.epochs.insert(actor.clone(), epoch).is_some_and(|was| epoch > was) {
                    taken.push((actor.clone(), holder));
                }
            }
        }
        for (actor, holder) in taken {
            if self.back_draw.choose(STEPPED_BACK_ONE_IN) == 0 {
                self.a_new_holders_clock_steps_back(&actor, holder)?;
            }
        }
        Ok(())
    }

    /// S-COMMIT-01's race at a counter record's new holder, in the written schedule's order (schedules.rs
    /// `taken_over_then_stepped_back`), each step under the seed's faults: a bump at the holder's front, which its epoch
    /// commits at its clock; the holder's wall clock stepped back, to a skew drawn below the one it has now, down to the
    /// widest a skew goes, both read without a creep's jump ahead, which is its own and ends by itself (`Sim::skew_ms`),
    /// as the seed's own clock skew steps a clock (crates/temper-sim/src/lib.rs `FaultKind::ClockSkew`, temperd's
    /// `skew_steps`), so the skew stays within the widest; and another bump there. A claimant takes a record over only once its own wall clock reads
    /// past the old holder's lease, which the old holder commits within (vendor/temperd/crates/ownership/src/lease.rs,
    /// actor.rs), so a clock stepped back before the takeover leaves the new holder's first commit after the old one's:
    /// the step back comes after the new holder commits. It is placed when the second bump's commit, on the holder's log,
    /// is stamped no later than the commit before it: the holder's clock read behind that commit, so its time is the
    /// record's last commit time (S-COMMIT-01: "the later of the holder's clock and the actor's last commit time"),
    /// which `commit_time_moves_only_forward` judges at every step. A bump not told committed there, a holder with no
    /// clock to step back or with its skew already at the widest behind, or a log that does not read is a race not
    /// placed, and the storm goes on. The reach line counts each step back taken (`Reach::backs`), and each race placed.
    fn a_new_holders_clock_steps_back(&mut self, actor: &str, holder: u64) -> Result<(), Failure> {
        let Some(first) = self.a_write(actor) else {
            return Ok(());
        };
        if self.a_bump_told_committed(holder, &first)?.is_none() {
            return Ok(());
        }
        if !self.has_a_clock(holder) {
            return Ok(());
        }
        let now = self.sim.skew_ms(holder);
        let widest = i64::try_from(WIDEST_SKEW_MS).unwrap_or(i64::MAX);
        let Some(below) = usize::try_from(now.saturating_add(widest))
            .ok()
            .filter(|below| *below > 0)
        else {
            return Ok(());
        };
        let to = i64::try_from(self.back_draw.choose(below))
            .unwrap_or(0)
            .saturating_sub(widest);
        self.apply(Step::SkewWall(holder, to.saturating_sub(now)))?;
        if let Some(reach) = self.reach.as_mut() {
            reach.backs = reach.backs.saturating_add(1);
        }
        let Some(second) = self.a_write(actor) else {
            return Ok(());
        };
        let Some(position) = self.a_bump_told_committed(holder, &second)? else {
            return Ok(());
        };
        let key = move_of(&second.body).map(|asked| asked.key);
        let read = self.observed(|seen| seen.log(holder, actor));
        let Ok(Some(log)) = read else {
            return Ok(());
        };
        let at = log.iter().position(|(_, commit)| {
            commit.position == position
                && matches!((&commit.key, &key), (CommitKey::Caller(held), Some(key)) if held.as_str() == key)
        });
        let this = at.and_then(|at| log.get(at)).map(|(_, commit)| commit);
        let before = at
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| log.get(at))
            .map(|(_, commit)| commit);
        let (Some(this), Some(before)) = (this, before) else {
            return Ok(());
        };
        if this.commit_time <= before.commit_time {
            if let Some(reach) = self.reach.as_mut() {
                reach.backs_placed = reach.backs_placed.saturating_add(1);
            }
            let ms = |commit: &CommitRecord| commit.commit_time.0.small();
            eprintln!(
                "note: seed {} clock back: {actor} at {position} on node {holder}, its clock's skew stepped back to {to} ms, \
                 committed at {:?} ms, the time of the commit at {} before it",
                self.swarm.seed,
                ms(this),
                before.position
            );
        }
        Ok(())
    }

    /// A storm move asked at this node's front, waited on to its end: the position its receipt names if its caller was
    /// told it committed.
    fn a_bump_told_committed(&mut self, node: u64, request: &Request) -> Result<Option<u64>, Failure> {
        let asked = self.ask(To::Prefer(node), request)?;
        Ok(match asked.ended.as_ref().and_then(Event::write_outcome) {
            Some(WriteOutcome::Committed { receipt }) => Some(receipt.position),
            _ => None,
        })
    }

    /// Whether this node has a wall clock: it has booted.
    fn has_a_clock(&self, node: u64) -> bool {
        let world = self.sim.world();
        world
            .nodes()
            .iter()
            .find(|view| view.id() == node)
            .and_then(|view| view.wall_ms())
            .is_some()
    }

    /// Time passes for one of `TIME_MS`, drawn from a stream of its own (`time_draw`), with every node's timers running,
    /// its work done and the seed's faults drawn meanwhile (`Sim::pass`), so that a timer the storm's apps arm comes due
    /// under them. It names every node of the run, not only those up as it begins, so that one that comes back meanwhile
    /// runs as soon as it is up, as grants_wait.rs passes its time. The fronts take no turn until the pass ends, as in
    /// temperd's own storm a time step is one step of its own (vendor/temperd/crates/dst/src/scenarios/mod.rs,
    /// `StormKind::Advance` and `StormKind::LeaseJump`), in which its client takes no step of its own.
    fn time_passes(&mut self) -> Result<(), Failure> {
        let ms = TIME_MS[self.time_draw.choose(TIME_MS.len())];
        let every = self.swarm.nodes.clone();
        self.sim.pass(ms, &every, &mut self.judge)
    }

    /// A caller asks again, at a node's front, a move of the storm's the client finished, under its own key (decision 208,
    /// S-COMMIT-03), each as likely: the same request, which may only get its first receipt; the same action with another
    /// input, which may not commit as a second write; or another action, which may not either, since a key is compared
    /// with its action (S-COMMIT-03: "the same key with a different action, params or principal is a typed conflict").
    /// Each is of the same record and caller, with input its action takes, so the kernel reaches the key's dedup and does
    /// not refuse the input first. For a counter, the same action with another input is a bump by one more than the move
    /// bumped, or a start from one more than it started from, and a stop, which takes none, is asked as another action
    /// instead; another action is a stop for a bump, and a bump by one for a start or a stop. No two of the counter's
    /// actions take one input, so another action of a counter's always carries other params too. A wait's moves take
    /// none, so for a wait both are another action with the same, empty, input, which only the action tells from a
    /// repeat: a settle for a poke, a poke for a settle or an open, a close for a reopen and a reopen for a close. A move
    /// of another app is asked again the same. With no move finished, a step of the seed's own schedule.
    fn a_key_again(&mut self) -> Result<(), Failure> {
        // Each storm move the client finished under its key, and whether it heard it committed. A key the client heard
        // commit is asked again whenever there is one, so another body meets the commit under its key, where S-COMMIT-03's
        // typed conflict is: a key with no commit behind it says nothing of a repeat.
        let earlier: Vec<(Request, MoveRequest, bool)> = self
            .judge
            .heard
            .iter()
            .filter(|heard| heard.is == Asks::UnderItsKey)
            .filter_map(|heard| Some((heard.request(), move_of(&heard.body)?, receipt_heard(heard))))
            .filter(|(_, asked, _)| asked.key.starts_with("storm-"))
            .collect();
        let committed: Vec<(Request, MoveRequest, bool)> =
            earlier.iter().filter(|(_, _, committed)| *committed).cloned().collect();
        let earlier = if committed.is_empty() { earlier } else { committed };
        let Some((same, asked, on_a_commit)) = earlier.get(self.again_draw.choose(earlier.len().max(1))).cloned()
        else {
            return self.steps(1);
        };
        let how = self.again_draw.choose(3);
        let at = self
            .written
            .iter()
            .find(|(actor, _)| *actor == same.actor)
            .map(|(_, at)| at.clone());
        // Whether this is another write under the key: then the write is kept for the audit (`Judge::other_writes`).
        let mut another = false;
        let request = match at {
            Some((place, set, record)) if how > 0 && set == COUNTER_SET => {
                another = true;
                let action = asked.action.as_str();
                let number = |name: &str| {
                    asked.input.iter().find_map(|(field, value)| match value {
                        temper_ir::values::Value::Int(number) if field == name => {
                            number.to_decimal().parse::<i128>().ok()
                        }
                        _ => None,
                    })
                };
                let one_more = |name: &str| {
                    let more = number(name).unwrap_or(0).saturating_add(1);
                    vec![(name.to_owned(), apps::int(more))]
                };
                let (action, input) = match (how, action) {
                    (1, "bump") => ("bump", one_more("amount")),
                    (1, "start") => ("start", one_more("from_count")),
                    (_, "bump") => ("stop", vec![]),
                    _ => ("bump", vec![("amount".to_owned(), apps::int(1))]),
                };
                let made = apps::a_move(
                    place,
                    (set.as_str(), record.as_str()),
                    (action, input),
                    asked.principal,
                    &asked.key,
                );
                // What it asked again: the same action with other input, or another action.
                let variant = if action == asked.action.as_str() { 1 } else { 2 };
                if let Some(reach) = self.reach.as_mut() {
                    reach.again(variant, on_a_commit);
                }
                made.map_err(|why| self.failed(format!("another body under {}'s key: {why}", asked.key)))?
            }
            Some((place, set, record)) if how > 0 && set == WAIT_SET => {
                another = true;
                let action = match asked.action.as_str() {
                    "poke" => "settle",
                    "reopen" => "close",
                    "close" => "reopen",
                    _ => "poke",
                };
                let made = apps::a_move(
                    place,
                    (set.as_str(), record.as_str()),
                    (action, asked.input.clone()),
                    asked.principal,
                    &asked.key,
                );
                if let Some(reach) = self.reach.as_mut() {
                    reach.again(2, on_a_commit);
                }
                made.map_err(|why| self.failed(format!("another action under {}'s key: {why}", asked.key)))?
            }
            _ => {
                if let Some(reach) = self.reach.as_mut() {
                    reach.again(0, on_a_commit);
                }
                same
            }
        };
        let nodes = self
            .sim
            .world()
            .nodes()
            .iter()
            .map(temper_sim::NodeView::id)
            .collect::<Vec<_>>();
        let to = nodes
            .get(self.again_draw.choose(nodes.len().max(1)))
            .map_or(To::Any, |node| To::Prefer(*node));
        if another {
            self.judge.other_writes.push(request.body.clone());
        }
        if self.swarm.flying == 1 {
            drop(self.ask(to, &request)?);
            return Ok(());
        }
        self.begin(to, &request)?;
        while self.front.in_flight() >= self.swarm.flying {
            if let Some(over) = self.drive()?.0.first() {
                return Err(self.unawaited(over));
            }
        }
        Ok(())
    }

    /// A person makes a new record, all its draws from a stream of its own (`make_draw`): its tenant's counter's first
    /// move (`start`) on an id none of the storm's records has had (`n<made>`), under a key of its own, from a count it
    /// draws, at a node it draws, left in flight as the storm's own requests are. With no counter, a step of the seed's
    /// schedule.
    fn a_make(&mut self) -> Result<(), Failure> {
        let at = self.make_draw.choose(self.places.len().max(1));
        let Some(place) = self.places.get(at).and_then(|tenant| tenant.counter) else {
            return self.steps(1);
        };
        self.made_new = self.made_new.saturating_add(1);
        let record = format!("n{}", self.made_new);
        let key = self.a_key();
        let person = self.make_draw.choose(self.swarm.people.max(1));
        let principal = apps::caller_as(place.tenant, CallerKind::Person, person);
        let from_count = i128::try_from(self.make_draw.choose(10)).unwrap_or(0);
        let input = vec![("from_count".to_owned(), apps::int(from_count))];
        let request = apps::a_move(place, (COUNTER_SET, &record), ("start", input), principal, &key)
            .map_err(|why| self.failed(format!("a new record's make: {why}")))?;
        self.wrote(&request.actor, (place, COUNTER_SET, &record));
        if let Some(reach) = self.reach.as_mut() {
            reach.makes = reach.makes.saturating_add(1);
            reach.make_keys.insert(key);
        }
        let nodes = self
            .sim
            .world()
            .nodes()
            .iter()
            .map(temper_sim::NodeView::id)
            .collect::<Vec<_>>();
        let to = nodes
            .get(self.make_draw.choose(nodes.len().max(1)))
            .map_or(To::Any, |node| To::Prefer(*node));
        if self.swarm.flying == 1 {
            drop(self.ask(to, &request)?);
            return Ok(());
        }
        self.begin(to, &request)?;
        while self.front.in_flight() >= self.swarm.flying {
            if let Some(over) = self.drive()?.0.first() {
                return Err(self.unawaited(over));
            }
        }
        Ok(())
    }

    /// A caller's next request: a move of one of the storm's records, in one tenant's app, by one of that tenant's
    /// callers, under a key of its own.
    fn a_request(&mut self) -> Option<Request> {
        self.asked = self.asked.saturating_add(1);
        let key = format!("storm-{}", self.asked);
        let tenant = self.a_tenant()?;
        let record = format!("r{}", self.draw.choose(self.swarm.records.max(1)));
        let kind = if self.draw.choose(ONE_IN) == 0 {
            // An app is no caller at the front today: it acts through its own follow-ons and effects inside the kernel,
            // which the storm reaches through moves that send. It comes back as a caller through the run credential
            // (S-POLICY-11) once that lands (the lead, 11 November).
            [CallerKind::AgentForPerson, CallerKind::Anonymous][self.draw.choose(2)]
        } else {
            CallerKind::Person
        };
        let person = self.people_draw.choose(self.swarm.people.max(1));
        let principal = apps::caller_as(
            tenant
                .counter
                .or(tenant.relay)
                .or(tenant.pager)
                .or(tenant.waits)
                .or(tenant.keyed)
                .or(tenant.teller)
                .or(tenant.ledger)?
                .tenant,
            kind,
            person,
        );
        // A caller asks a move of an app its tenant has installed.
        let installed = [
            (tenant.counter, [0, 1, 2].as_slice()),
            (tenant.relay, [3, 4].as_slice()),
            (tenant.pager, [5, 6].as_slice()),
            (tenant.waits, [7, 8, 9, 10, 11].as_slice()),
            (tenant.keyed, [12].as_slice()),
            (tenant.teller, [13, 14].as_slice()),
            (tenant.ledger, [15, 16, 17, 18].as_slice()),
        ];
        let moves: Vec<usize> = installed
            .iter()
            .filter(|(app, _)| app.is_some())
            .flat_map(|(_, moves)| moves.iter().copied())
            .collect();
        let drawn = if self.shape.draws_an_app_first {
            // `Storm::draws_an_app_first`: one installed app, each as likely, then one of its moves.
            let apps = installed
                .iter()
                .filter(|(app, _)| app.is_some())
                .map(|(_, moves)| *moves)
                .collect::<Vec<_>>();
            let of_one = apps.get(self.draw.choose(apps.len().max(1)))?;
            of_one.get(self.draw.choose(of_one.len().max(1))).copied()?
        } else {
            moves.get(self.draw.choose(moves.len().max(1))).copied()?
        };
        // A move but a make names, as likely as each record of its type its tenant's callers made (one the client heard a
        // move of commit), one more: a record of the type they asked of and heard no commit on, which may be one whose make
        // is still in flight or was told nothing, or the fresh id when there is none, so a move racing its record's make,
        // or on one never made, is still asked. Drawn on a fresh id every time, nearly every such move was refused as of no
        // such record (storm seed 1 at 642b58a63: 4 moves, each a page's ask_again on a page no one asked, each refused
        // NoSuchRecord). With none of its type made yet, that type's make is asked instead, on the fresh id.
        let made_of = |place: Option<Place>, set: &'static str, make: usize| place.map(|place| (place, set, make));
        let needs = match drawn {
            1 | 2 => made_of(tenant.counter, COUNTER_SET, 0),
            6 => made_of(tenant.pager, PAGE_SET, 5),
            8..=11 => made_of(tenant.waits, WAIT_SET, 7),
            14 => made_of(tenant.teller, TELL_SET, 13),
            16..=18 => made_of(tenant.ledger, ENTRY_SET, 15),
            _ => None,
        };
        let (drawn, record) = match needs {
            Some((place, set, make)) => {
                let made = self.made_records(place, set);
                if made.is_empty() {
                    (make, record)
                } else {
                    let at = self.draw.choose(made.len().saturating_add(1));
                    // A tell's id is its own, `t<asked>`, as its make names it, not a `r<n>`.
                    let fresh = if set == TELL_SET {
                        format!("t{}", self.asked)
                    } else {
                        record
                    };
                    match made.get(at) {
                        Some(id) => {
                            // Now and then, among the moves the record's status, as the client heard it, takes.
                            let status = self.heard_status.get(&place.record(set, id)).cloned();
                            let drawn_by = status.filter(|_| self.draw.choose(BY_STATUS_ONE_IN) == 0);
                            let takes = drawn_by.map(|status| self.moves_its_status_takes(place, set, &status));
                            match takes.as_deref() {
                                Some(takes) if !takes.is_empty() => {
                                    let count = self.by_status.entry(set.to_owned()).or_default();
                                    *count = count.saturating_add(1);
                                    (
                                        takes.get(self.draw.choose(takes.len())).copied().unwrap_or(drawn),
                                        id.clone(),
                                    )
                                }
                                _ => (drawn, id.clone()),
                            }
                        }
                        None => (drawn, self.one_not_heard_made(place, set).unwrap_or(fresh)),
                    }
                }
            }
            None => (drawn, record),
        };
        // A make names a record of its type no one made yet, so it isn't refused as one there already, which would starve
        // the run of commits the other way; with every one of the run's records of that type made, it names a made one,
        // which its app refuses.
        let make_of = match drawn {
            0 => tenant.counter.map(|place| (place, COUNTER_SET)),
            3 => tenant.relay.map(|place| (place, DESK_SET)),
            4 => tenant.relay.map(|place| (place, RUNNER_SET)),
            5 => tenant.pager.map(|place| (place, PAGE_SET)),
            7 => tenant.waits.map(|place| (place, WAIT_SET)),
            15 => tenant.ledger.map(|place| (place, ENTRY_SET)),
            _ => None,
        };
        let record = match make_of {
            Some((place, set)) => {
                let made = self.made_records(place, set);
                let fresh: Vec<String> = (0..self.swarm.records.max(1))
                    .map(|n| format!("r{n}"))
                    .filter(|id| !made.contains(id))
                    .collect();
                fresh
                    .get(self.draw.choose(fresh.len().max(1)))
                    .cloned()
                    .unwrap_or(record)
            }
            None => record,
        };
        let &(set, action) = STORM_MOVES.get(drawn)?;
        let (place, set, action, input) = match drawn {
            0 => (
                tenant.counter?,
                set,
                action,
                vec![("from_count".to_owned(), apps::int(0))],
            ),
            1 => (tenant.counter?, set, action, vec![("amount".to_owned(), apps::int(1))]),
            2 => (tenant.counter?, set, action, vec![]),
            3 => (tenant.relay?, set, action, vec![]),
            // A page asks the pager's calling module's run, and asks it again once that has ended.
            5 => (
                tenant.pager?,
                set,
                action,
                vec![("path".to_owned(), apps::text(&format!("page-{record}")))],
            ),
            6 => (tenant.pager?, set, action, vec![]),
            // A wait: opened, poked, settled, reopened or closed, each by its caller; its timer's fire is the step's.
            7..=11 => (tenant.waits?, set, action, vec![]),
            // An entry: opened, amended, posted or settled, each by its caller; its policy lets only a clerk post, and
            // amend only a draft, and its guard lets only its post's timer settle it, so a caller's settle is refused.
            15..=18 => {
                let ledger = tenant.ledger?;
                // A post, now and then, by the person whose clerk role the client last heard given or taken there.
                let clerk = self
                    .clerks_told
                    .iter()
                    .rev()
                    .find(|(at, ..)| *at == ledger)
                    .map(|(_, who, _)| *who);
                if let (17, Some(clerk)) = (drawn, clerk)
                    && self.clerk_draw.choose(BY_A_CLERK_ONE_IN) == 0
                {
                    let principal = apps::caller_as(ledger.tenant, kind, clerk);
                    let request = apps::a_move(ledger, (set, &record), (action, vec![]), principal, &key).ok()?;
                    self.wrote(&request.actor, (ledger, set, &record));
                    return Some(request);
                }
                (ledger, set, action, vec![])
            }
            // A job asks the keyed app's calling module's run, which calls its destination twice, each call signed at send
            // time with the destination's key: each job its own record, so each ask is a first move.
            12 => {
                let job = format!("j{}", self.asked);
                // The far side writes the key it was sent back in its answer, as a careless provider might: what comes
                // back through the request handler must hold none of it (S-DOOR-02), which inv_keys.rs's look at the logs judges.
                let (_, [a, b, c, d]) = KEYED_DESTINATION;
                self.outside.answer(
                    IpAddr::V4(Ipv4Addr::new(a, b, c, d)),
                    &format!("/v1/first/{job}"),
                    Answer::plain(200, super::inv_keys::KEY_CANARY),
                );
                let place = tenant.keyed?;
                let request = apps::a_move(place, (set, &job), (action, job_ask(&job)), principal, &key).ok()?;
                self.wrote(&request.actor, (place, set, &job));
                return Some(request);
            }
            // A tell asks one effect of each of the teller's destinations, each tell its own record, so each is a first
            // move, and each of its targets follows its destination's script (`tell_turns`).
            13 => {
                let place = tenant.teller?;
                let tell = format!("t{}", self.asked);
                let path = format!("tell/{tell}");
                for (at, (_, [a, b, c, d])) in TELLER_DESTINATIONS.into_iter().enumerate() {
                    let address = IpAddr::V4(Ipv4Addr::new(a, b, c, d));
                    self.outside.turns(address, &format!("/v1/{path}"), tell_turns(at));
                }
                let asked = ("path".to_owned(), apps::text(&path));
                let request = apps::a_move(place, (set, &tell), (action, vec![asked]), principal, &key).ok()?;
                self.wrote(&request.actor, (place, set, &tell));
                return Some(request);
            }
            // An again asks a second effect of a tell its tenant's callers made, which waits behind any of its record's
            // still in flight; or, by the slot beside the made ones, a tell not heard made or a fresh one.
            14 => {
                let place = tenant.teller?;
                let tell = record.clone();
                // A tell no caller asked yet, the slot's fresh one, has its targets follow their destinations' scripts as a
                // first tell's do, so the quiet phase's first tell of it, and any effect it asks, meets the far side's
                // faults and is not answered at once.
                if !self
                    .written
                    .iter()
                    .any(|(_, (at, of, id))| *at == place && of == TELL_SET && *id == tell)
                {
                    let path = format!("tell/{tell}");
                    for (at, (_, [a, b, c, d])) in TELLER_DESTINATIONS.into_iter().enumerate() {
                        let address = IpAddr::V4(Ipv4Addr::new(a, b, c, d));
                        self.outside.turns(address, &format!("/v1/{path}"), tell_turns(at));
                    }
                }
                let request = apps::a_move(place, (set, &tell), (action, vec![]), principal, &key).ok()?;
                self.wrote(&request.actor, (place, set, &tell));
                return Some(request);
            }
            _ => {
                // A runner's desk is one its own app's callers made, or as likely one more, a desk they asked of and heard
                // no commit on or a fresh one, or now and then another tenant's, by its whole name; with no desk made yet,
                // a desk's open is asked instead.
                let relay = tenant.relay?;
                let desks = self.made_records(relay, DESK_SET);
                let desk = if desks.is_empty() {
                    None
                } else {
                    let at = self.draw.choose(desks.len().saturating_add(1));
                    let fresh = format!("r{}", self.draw.choose(self.swarm.records.max(1)));
                    Some(
                        desks
                            .get(at)
                            .cloned()
                            .unwrap_or_else(|| self.one_not_heard_made(relay, DESK_SET).unwrap_or(fresh)),
                    )
                };
                match desk {
                    // A desk's open, its type's first move in the table.
                    None => {
                        let &(set, action) = STORM_MOVES.iter().find(|(of, _)| *of == DESK_SET)?;
                        (relay, set, action, vec![])
                    }
                    Some(desk) => {
                        let other = if self.draw.choose(ONE_IN) == 0 {
                            self.a_tenant().and_then(|other| other.relay)
                        } else {
                            None
                        };
                        let desk = other.map_or_else(|| desk.clone(), |other| other.record(DESK_SET, &desk));
                        (
                            relay,
                            set,
                            action,
                            vec![("desk".to_owned(), apps::id(DESK_SET, &desk)?)],
                        )
                    }
                }
            }
        };
        let request = apps::a_move(place, (set, &record), (action, input), principal, &key).ok()?;
        self.wrote(&request.actor, (place, set, &record));
        Some(request)
    }

    /// The platform gives a grant on one of a tenant's installed apps to one of that tenant's people, or takes one, through
    /// a node's front (`POST /tenants/<tenant>/apps/<app>/grants`, and its `/take`; S-POLICY-03, S-POLICY-09,
    /// S-POLICY-10), its choices on a stream of its own. It asks for an approver, which a bundle need not declare, or now
    /// and then for a role no app of the storm's declares, which is refused as no grant its bundle can give, and its take
    /// as no such grant. On the ledger it asks, in place of an approver, the clerk role its bundle declares, which its
    /// policy lets post an entry, so a grant given or taken changes what a node decides of that move (S-POLICY-04,
    /// `grants_reach_in_time`). What the app's control actor answers, grant by grant, is held to what it told before by
    /// `grants_held_as_told` (inv_grants_told.rs); this step holds the front's answer to the platform to that actor's reply,
    /// as production answers it. No grant changes a decision of the other apps, whose policies let every person move.
    fn a_grant(&mut self) -> Result<(), Failure> {
        let at = self.grants_draw.choose(self.places.len().max(1));
        let installed: Vec<Place> = self
            .places
            .get(at)
            .map(|tenant| {
                [
                    tenant.counter,
                    tenant.relay,
                    tenant.pager,
                    tenant.waits,
                    tenant.keyed,
                    tenant.teller,
                    tenant.ledger,
                ]
                .into_iter()
                .flatten()
                .collect()
            })
            .unwrap_or_default();
        let Some(place) = installed.get(self.grants_draw.choose(installed.len().max(1))).copied() else {
            return self.steps(1);
        };
        let Some((app, made)) = self.front_of(place).map(|(app, made)| (app, made.clone())) else {
            return self.steps(1);
        };
        let person = self.grants_draw.choose(self.swarm.people.max(1));
        let take = self.grants_draw.choose(2) == 0;
        let role = self.grants_draw.choose(ROLE_ONE_IN) == 0;
        // On the ledger, the role it declares in place of an approver, which no move of the storm's asks for there.
        let on_the_ledger = self.places.iter().any(|tenant| tenant.ledger == Some(place));
        let gives = if role {
            format!(r#""role":"{UNDECLARED_ROLE}""#)
        } else if on_the_ledger {
            format!(r#""role":"{CLERK}""#)
        } else {
            r#""approver":true"#.to_owned()
        };
        let body = format!(
            r#"{{"issuer":"{}","subject":"{}",{gives}}}"#,
            made.issuer.name,
            person_of(person, &made.tenant)
        );
        let path = format!(
            "/tenants/{}/apps/{app}/grants{}",
            made.tenant,
            if take { "/take" } else { "" }
        );
        let key = self.a_key();
        let platform = (self.platform.clone(), "platform".to_owned(), "operator".to_owned());
        let refusals = ["bad_grant", "no_such_grant", "no_change"];
        let (caller, heard) = self.at_ingress_as(("POST", &path), (&key, &[]), &platform, &body, (&refusals, None))?;
        // What the front told the platform is what the control actor answered its shell, as production answers it
        // (`temper_api::refusal::of_control`): a 200 for a commit, a refusal's own answer for a refusal, and for an ask
        // with no answer a 503 or nothing. What that actor's answers are, grant by grant, `grants_held_as_told` holds.
        let Some(answer) = heard.as_ref().filter(|answer| !front::unavailable(answer)) else {
            return Ok(());
        };
        let control = place.control();
        let asked = self.judge.heard.iter().rev().find(|one| {
            one.front_request == Some(caller)
                && one.actor == control
                && matches!(
                    ControlRequest::from_bytes(&one.body),
                    Ok(ControlRequest::Give { .. } | ControlRequest::Take { .. })
                )
        });
        let replied = asked.and_then(|one| match &one.ended {
            Some(Event::Answered { reply, .. }) => ControlReply::from_bytes(reply).ok(),
            _ => None,
        });
        let as_answered = |production: &temper_api::ApiAnswer| {
            production.status == answer.status && front::said(production, "code") == front::said(answer, "code")
        };
        let faithful = match &replied {
            Some(ControlReply::Committed { .. }) => front::done(answer),
            Some(ControlReply::Refused { reason }) => as_answered(&temper_api::refusal::of_control(reason)),
            _ => false,
        };
        if !faithful {
            return Err(self.failed(format!(
                "POST {path} {body} was told {} {}, where its app's control actor answered {replied:?}",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            )));
        }
        if on_the_ledger && !role && matches!(replied, Some(ControlReply::Committed { .. })) {
            self.clerks_told.push((place, person, !take));
            if self.clerk_draw.choose(CLERK_POSTS_ONE_IN) == 0 {
                return self.a_clerks_post(place, person);
            }
        }
        Ok(())
    }

    /// Time passes past the grants' window (`CLERK_WAIT_MS`), the seed's faults drawn meanwhile, and then this person,
    /// whose clerk role the client just heard given or taken on this ledger, posts one of its entries the client heard
    /// made, under a key of its own, at a node it draws, left in flight as the storm's own requests are, all its draws
    /// from the clerks' stream: the post a grant's change changes, whatever status its entry is in, since the policy
    /// decides it before its step does. With no entry made, nothing more.
    fn a_clerks_post(&mut self, ledger: Place, person: usize) -> Result<(), Failure> {
        let entries = self.made_records(ledger, ENTRY_SET);
        let Some(entry) = entries.get(self.clerk_draw.choose(entries.len().max(1))).cloned() else {
            return Ok(());
        };
        let ms = CLERK_WAIT_MS[self.clerk_draw.choose(CLERK_WAIT_MS.len())];
        let every = self.swarm.nodes.clone();
        self.sim.pass(ms, &every, &mut self.judge)?;
        self.asked = self.asked.saturating_add(1);
        let key = format!("storm-{}", self.asked);
        let principal = apps::caller_as(ledger.tenant, CallerKind::Person, person);
        let request = apps::a_move(ledger, (ENTRY_SET, &entry), ("post", vec![]), principal, &key)
            .map_err(|why| self.failed(format!("a clerk's post: {why}")))?;
        self.wrote(&request.actor, (ledger, ENTRY_SET, &entry));
        let nodes: Vec<u64> = self.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
        let to = nodes
            .get(self.clerk_draw.choose(nodes.len().max(1)))
            .map_or(To::Any, |node| To::Prefer(*node));
        if self.swarm.flying == 1 {
            drop(self.ask(to, &request)?);
            return Ok(());
        }
        self.begin(to, &request)?;
        while self.front.in_flight() >= self.swarm.flying {
            if let Some(over) = self.drive()?.0.first() {
                return Err(self.unawaited(over));
            }
        }
        Ok(())
    }

    /// A person of a tenant reads one of its installed apps through a node's front, by production's GET routes, its choices
    /// on a stream of its own: a record a caller wrote, or now and then one of a type the app has that none may have, as
    /// the record itself, its history (`$history`) or its commits (`$commits`); or a list of its type. A read asks for
    /// no change, so it takes no key, and its caller tries it again as a write's caller does. What the front tells it is
    /// held to what production answers a read with: done, no such record (a record's read or its history's), not
    /// allowed, or unavailable; and a record's read or its history's told done names the position it reflects. What a
    /// read reflects is the invariants' to judge, by what the one client heard its shell ask of the record's actor
    /// (inv_durable's and inv_holder's read arms, and the audit's read rule, S-LOG-02); whether a read's decision is its
    /// app's policy's (S-READ-01) is a suite invariant of its own, not this step's.
    fn a_read(&mut self) -> Result<(), Failure> {
        let at = self.reads_draw.choose(self.places.len().max(1));
        let installed: Vec<(Place, &[&str])> = self
            .places
            .get(at)
            .map(|tenant| {
                [
                    (tenant.counter, &[COUNTER_SET][..]),
                    (tenant.relay, &[DESK_SET, RUNNER_SET][..]),
                    (tenant.pager, &[PAGE_SET][..]),
                    (tenant.waits, &[WAIT_SET][..]),
                    (tenant.keyed, &[JOB_SET][..]),
                    (tenant.teller, &[TELL_SET][..]),
                    (tenant.ledger, &[ENTRY_SET][..]),
                ]
                .into_iter()
                .filter_map(|(place, sets)| Some((place?, sets)))
                .collect()
            })
            .unwrap_or_default();
        let Some((place, sets)) = installed.get(self.reads_draw.choose(installed.len().max(1))).copied() else {
            return self.steps(1);
        };
        let Some((app, made)) = self.front_of(place).map(|(app, made)| (app, made.clone())) else {
            return self.steps(1);
        };
        let written: Vec<(String, String)> = self
            .written
            .iter()
            .filter(|(_, (of, ..))| *of == place)
            .map(|(_, (_, set, record))| (set.clone(), record.clone()))
            .collect();
        let one = written.get(self.reads_draw.choose(written.len().max(1))).cloned();
        let (set, record) = match one {
            Some(one) if self.reads_draw.choose(ONE_IN) != 0 => one,
            _ => {
                let set = sets
                    .get(self.reads_draw.choose(sets.len().max(1)))
                    .copied()
                    .unwrap_or(COUNTER_SET);
                (
                    set.to_owned(),
                    format!("r{}", self.reads_draw.choose(self.swarm.records.max(1))),
                )
            }
        };
        let route = self.reads_draw.choose(READ_ROUTES);
        let of_one = format!("/apps/{app}/tdata/{set}('{record}')");
        let path = match route {
            0 => of_one,
            1 => format!("{of_one}/$history"),
            2 => format!("{of_one}/$commits"),
            _ => format!("/apps/{app}/tdata/{set}"),
        };
        let person = self.reads_draw.choose(self.swarm.people.max(1));
        let signer = Signer {
            issuer: made.issuer.clone(),
            audience: AUDIENCE.to_owned(),
            subject: person_of(person, &made.tenant),
            program: None,
        };
        let nodes: Vec<u64> = self.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
        let first = nodes
            .get(self.reads_draw.choose(nodes.len().max(1)))
            .map_or(To::Any, |node| To::Prefer(*node));
        let caller = self.a_reader(first, &path, &signer);
        // No node took work in all its tries: it was told nothing.
        let Some(answer) = self.until_over(caller)? else {
            return Ok(());
        };
        let code = front::said(&answer, "code");
        let as_a_read = match answer.status {
            200 => route > 1 || position_told(&answer).is_some(),
            404 => route <= 1 && code.as_deref() == Some("no_such_record"),
            403 => code.as_deref() == Some("not_allowed"),
            503 => true,
            _ => false,
        };
        // A read told anything else claims more than the kernel knows (S-COMMIT-02), as an issuer's actor whose listing
        // failed, read as holding no files, tells a sign-in 401 unknown_issuer. Its plant is the plant writer's
        // (plants/S-COMMIT-02/a-failed-listing-reads-as-no-files, v2-dst-claims), caught by this line.
        // check = "a_storm_holds_every_invariant"
        // covers = ["S-COMMIT-02"] owner = "v2-dst-suite"
        // route = "dst"
        if !as_a_read {
            return Err(self.failed(format!(
                "GET {path} as {} was told {} {}, where a read is told done (a record's or its history's naming the \
                 position it reflects), no such record (a record's or its history's), not allowed or unavailable",
                signer.subject,
                answer.status,
                String::from_utf8_lossy(&answer.body)
            )));
        }
        Ok(())
    }

    /// Of a storm (`Storm::asks_again_in_the_quiet`), once the quiet phase has seen its install path go through with the
    /// faults stopped: one of each tenant's people asks a make of a counter record no caller of the storm names, in each
    /// tenant whose counter is installed, and the record is kept among those written to (`wrote`), so the quiet phase
    /// holds each counter to deciding a write of its own after healing, as it holds every actor the storm asked. The
    /// storm's own writes may all end with no receipt (storm seed 68: two, neither reached its record), or
    /// none (a 40-step storm may draw no request: seeds 61, 84 and 154 at task t-v2-dst-liveness), and the installs
    /// storm's path may have installed nothing its callers could ask of under its faults; a counter installed is one that
    /// takes a write. Of a written schedule, nothing: it holds its own race.
    pub fn ask_each_counter_a_write(&mut self) -> Result<(), Failure> {
        if !self.shape.asks_again_in_the_quiet {
            return Ok(());
        }
        let counters: Vec<Place> = self.places.iter().filter_map(|tenant| tenant.counter).collect();
        for place in counters {
            let key = self.a_key();
            let input = vec![("from_count".to_owned(), apps::int(0))];
            let principal = apps::caller(place.tenant, CallerKind::Person);
            let request = apps::a_move(place, (COUNTER_SET, QUIET_RECORD), ("start", input), principal, &key)
                .map_err(|why| self.failed(why))?;
            self.wrote(&request.actor, (place, COUNTER_SET, QUIET_RECORD));
            drop(self.ask(To::Any, &request)?);
        }
        Ok(())
    }

    /// This actor kept among those a caller has written to, by its app's place, its record's type and its id, so that the
    /// quiet phase asks it a write of its own: the storm's requests keep theirs so, and a written schedule's.
    pub fn wrote(&mut self, actor: &str, (place, set, record): (Place, &str, &str)) {
        if !self.written.iter().any(|(name, _)| name == actor) {
            self.written
                .push((actor.to_owned(), (place, set.to_owned(), record.to_owned())));
        }
    }

    /// One of the records of this type in this app a caller asked of and the client heard no move of commit on, each as
    /// likely, on the storm's steps stream, if there is one: one whose make is still in flight, was told 503 or was
    /// refused, so each such make can be raced and none pins the slot.
    fn one_not_heard_made(&mut self, place: Place, set: &str) -> Option<String> {
        let mut ids: Vec<String> = vec![];
        for (actor, (at, of, id)) in &self.written {
            if *at == place && of == set && !self.committed_on.contains(actor) && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        let at = self.draw.choose(ids.len().max(1));
        ids.get(at).cloned()
    }

    /// The app installed at this place, as the storm loaded it.
    fn app_at(&self, place: Place) -> Option<&App> {
        let (id, made) = self.front_of(place)?;
        let (index, _) = made.apps.iter().find(|(_, made)| *made == id)?;
        self.fixtures.get(*index).map(|loaded| &loaded.app)
    }

    /// The status this committed move leaves its record in, by its action's status writes in its app's IR, read as
    /// the loader's checks read them (`sheet_reads::status_writes`, which takes a status by its constructor, as the
    /// Quint generator writes it, or by a literal): one status, a first move that writes none starting in its
    /// record's first status, unchanged (`Some(None)`) when no write sets it, and not known (`None`) when one may
    /// leave more than one status or computes it, or the move's app or action can't be found.
    fn status_after(&self, request: &Request) -> Option<Option<Name>> {
        let asked = move_of(&request.body)?;
        let place = self
            .places
            .iter()
            .flat_map(|tenant| {
                [
                    tenant.counter,
                    tenant.relay,
                    tenant.pager,
                    tenant.waits,
                    tenant.keyed,
                    tenant.teller,
                    tenant.ledger,
                ]
            })
            .flatten()
            .find(|place| request.actor.starts_with(&place.actor("")))?;
        let app = self.app_at(place)?;
        let record = app.record(&asked.set)?;
        let action = app.action(&asked.set, &asked.action)?;
        let one = |after: StatusAfter| match after {
            StatusAfter::OneOf(statuses) if statuses.len() == 1 => statuses.into_iter().next(),
            StatusAfter::OneOf(_) | StatusAfter::Computed(_) => None,
        };
        let mut left = None;
        for write in status_writes(app, action).into_iter().filter(|write| write.own_record) {
            left = Some(one(write.after)?);
        }
        if left.is_none() && matches!(action.sources, Sources::Absent | Sources::Imported) {
            left = Some(one(starting_status(record))?);
        }
        Some(left)
    }

    /// The storm's moves of this record's type in this app that its app's IR lets a record in this status take.
    fn moves_its_status_takes(&self, place: Place, set: &str, status: &Name) -> Vec<usize> {
        let Some(app) = self.app_at(place) else {
            return vec![];
        };
        let takes = |sources: &Sources| match sources {
            Sources::Statuses(from) | Sources::Opening(from) => from.contains(status),
            Sources::Absent | Sources::Imported => false,
        };
        STORM_MOVES
            .iter()
            .enumerate()
            .filter(|(_, (of, _))| *of == set)
            .filter(|(_, (of, action))| {
                let (Ok(of), Ok(action)) = (Name::parse(of), Name::parse(action)) else {
                    return false;
                };
                app.action(&of, &action).is_some_and(|action| takes(&action.sources))
            })
            .map(|(drawn, _)| drawn)
            .collect()
    }

    /// The records of this type in this app that a move of the client's was heard to commit on, each once, by id.
    fn made_records(&self, place: Place, set: &str) -> Vec<String> {
        let mut ids: Vec<String> = vec![];
        for (actor, (at, of, id)) in &self.written {
            if *at == place && of == set && self.committed_on.contains(actor) && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        ids
    }

    /// One of the storm's tenants, each as likely.
    fn a_tenant(&mut self) -> Option<Tenant> {
        let at = self.draw.choose(self.places.len().max(1));
        self.places.get(at).copied()
    }

    /// What an observer sees of the run now, read once into plain data, for its invariants' look at its end.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let world = self.sim.world();
        let judge = &self.judge;
        let seen = Observed::of(
            &world,
            (&judge.heard, &judge.asking, (&judge.runs, &judge.control_commits)),
            &judge.actors,
            (&judge.apps, &judge.served),
        )
        .trying(&judge.tried, &judge.taken);
        // Each actor a client asked of, and each app's control actor, as the bucket's files rebuild it, for the audit's
        // look after the quiet phase and grants_reach_in_time's at the end.
        let rebuilt = judge
            .actors
            .iter()
            .chain(judge.served.iter().map(|(control, _)| control))
            .map(|actor| (actor.clone(), self.sim.rebuilt_rows(actor)))
            .collect();
        Snapshot::of(&seen, (self.sim.seed(), world.transition(), self.sim.trace_hash()))
            .holding_the_bucket(rebuilt)
            .after_nothing_asked(judge.nothing_asked)
    }

    /// How the run ended: what broke, if anything did, its invariants' look at its end among it. A run that ends with
    /// nothing broken has that look here, as the storm's entry has it after its quiet phase, so what an invariant put
    /// off till a later look is judged before any run that holds them passes.
    #[must_use]
    pub fn ended(&self, failure: Option<Failure>) -> Ending {
        let failure = failure.or_else(|| self.judge.at_the_end(self.snapshot()).err());
        match failure {
            Some(failure) => Ending::failed(
                failure.trace,
                format!("transition {}: {}", failure.transition, failure.message),
            ),
            None => Ending::passed(self.sim.trace_hash()),
        }
    }
}

/// The caller's move an ask carries, in whichever of the kernel's forms the shell asked it: as it came, under a
/// condition, with the claims it was granted, or of its record's set. The quiet phase asks again by the caller's move.
/// How far a storm that asks again in its quiet phase reached under its faults (`Storm::asks_again_in_the_quiet`), for
/// the reach floors (decision 208): its keyed moves at the nodes' fronts, how many of them its shell asked of their
/// record's actor, and how many were told committed; and its key-again steps by what they asked again (the same
/// request, the same action with other input, or another action), each drawn and drawn on a key the client had heard
/// commit.
#[derive(Clone, Debug, Default)]
struct Reach {
    writes: u64,
    reached: u64,
    committed: u64,
    again: [(u64, u64); 3],
    /// The new records' makes it asked (`Run::a_make`), by their keys, and how many were told committed.
    makes: u64,
    make_keys: BTreeSet<String>,
    makes_committed: u64,
    /// Of a storm that steps a new holder's clock back (`Storm::steps_a_new_holder_back`): how many times S-COMMIT-01's
    /// race at a new holder stepped its clock back, once the bump before was told committed there, and on how many the
    /// race was placed (`Run::a_new_holders_clock_steps_back`).
    steps_back: bool,
    backs: u64,
    backs_placed: u64,
}

impl Reach {
    /// One key-again step, by what it asked again (`how`: 0 the same request, 1 other input, 2 another action), and
    /// whether the key it asked under had a commit the client heard.
    fn again(&mut self, how: usize, on_a_commit: bool) {
        if let Some((drawn, committed)) = self.again.get_mut(how) {
            *drawn = drawn.saturating_add(1);
            *committed = committed.saturating_add(u64::from(on_a_commit));
        }
    }

    fn summary(&self) -> String {
        let [same, input, action] = self.again;
        format!(
            "storm writes {}, reached their record {}, committed under faults {}; key again: the same request {} ({} on a \
             committed key), other input {} ({}), another action {} ({}); new records made {} ({} committed)",
            self.writes,
            self.reached,
            self.committed,
            same.0,
            same.1,
            input.0,
            input.1,
            action.0,
            action.1,
            self.makes,
            self.makes_committed
        ) + &if self.steps_back {
            format!(
                "; a new holder's clock stepped back {} ({} placed)",
                self.backs, self.backs_placed
            )
        } else {
            String::new()
        }
    }
}

/// Whether the client heard this ask told a receipt: committed, the first time or as a repeat.
fn receipt_heard(heard: &Heard) -> bool {
    let Some(Event::Answered { reply, .. }) = heard.ended.as_ref() else {
        return false;
    };
    matches!(
        MoveReply::from_bytes(reply),
        Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
    )
}

pub fn move_of(body: &[u8]) -> Option<MoveRequest> {
    if let Ok(asked) = MoveRequest::from_bytes(body) {
        return Some(asked);
    }
    if let Ok(asked) = Conditional::from_bytes(body) {
        return Some(asked.request);
    }
    if let Ok(asked) = GrantedMove::from_bytes(body) {
        return Some(asked.request);
    }
    AskedOfASet::from_bytes(body)
        .ok()
        .and_then(|asked| move_of(&asked.asked))
}

/// The subject a tenant's person signs in as, the tenant by the id the API named it by: person 0 is its apps' maker.
pub fn person_of(person: usize, tenant: &str) -> String {
    format!("person-{person}-of-{tenant}")
}

/// A value a key's write holds, its letters drawn from this stream of the seed's.
fn a_value(seed: u64, stream: &str) -> String {
    let mut drawn = Schedule::stream(seed, stream);
    (0..OWN_KEY_VALUE_CHARS)
        .map(|_| char::from(b'a'.saturating_add(u8::try_from(drawn.choose(26)).unwrap_or(0))))
        .collect()
}

/// The log position a move's 200 names (`"position": <n>`), as temper-api answers a receipt.
fn position_told(answer: &temper_api::ApiAnswer) -> Option<u64> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let key = r#""position""#;
    let after = &body[body.find(key)?.saturating_add(key.len())..];
    let digits = after.trim_start().strip_prefix(':')?.trim_start();
    digits[..digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len())]
        .parse()
        .ok()
}

/// An answer that says its try stopped before its key was looked up, which settles nothing of the ask (DST findings 185).
fn stopped_before_its_key(heard: &Heard) -> bool {
    matches!(
        &heard.ended,
        Some(Event::Answered { reply, .. }) if matches!(MoveReply::from_bytes(reply), Ok(MoveReply::BeforeItsKey { .. }))
    )
}
