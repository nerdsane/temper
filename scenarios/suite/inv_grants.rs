//! A grant's change reaches each move in its window, and no move before it (S-POLICY-04, decision 178). As decision 200
//! gives the window, and decision 210 counts it: a node that doesn't hold an app's control actor decides a caller's
//! request under the grants it last adopted for at most 10 s since it sent the ask that answer answered, on its
//! monotonic clock, so no answer is more than 10 s stale however long it took; and the control actor's holder decides
//! under its own latest commit (DST-FINDINGS 179). So the window is judged on the deciding node's own monotonic clock,
//! with the judge's own 10 s (`WINDOW_MS`): over the span of a run of the move on its node, from its start to its end
//! (`Sees::runs`; a request a node's request handler answered itself is a run that begins and ends at once), against when that
//! node's life sent the ask of each answer of the control log it heard (`Sees::grants_heard`), each answer it may have
//! been decided under held to every change of that log its client heard committed before that ask was sent
//! (`Sees::control_commits`). There is no margin for skew, since no wall clock is read. On the run's clock the rule is
//! the same, the node's monotonic clock being the run's less the pauses the simulator put on that node; across a pause
//! it is not judged on the run's clock, since until the barrier S-POLICY-04 bounds staleness only on the node's own
//! clock (decisions 141, 178, 210). The exact boundary, 10 000 ms passing and 10 001 breaking, is production's `<=`
//! alone: the judge reads a run's clock over its span, and no run pins a decision to the millisecond on another node's
//! clock. No move answered before a change was asked for is decided under it. This file is the one owner of that
//! promise, the refused moves' half among it (inv_authz's refusal side, which judged those, is retired).
//!
//! What an observer sees of it: each move the one client heard decided by the policy (`Applied`, its first receipt
//! `Replayed`, or `Refused` with `PolicyRefused`) and each app's control log as nodes serve it. A move is taken up at
//! the first look that sees it answered, and judged against the states of its app's control log its deciding node may
//! have decided it under:
//! - on the holder: from the shortest prefix holding every change of that log the client heard committed before the
//!   move was sent, to the last state before the first commit of that log made under a key the client first asked after
//!   the move ended, which came after the move was decided, as the log is served when the move is judged, by the holder
//!   or else by the node holding the control actor then. A key asked again from before the move, as the quiet phase
//!   asks, proves nothing either way; a change under such a key that landed late, or one the kernel made under no
//!   caller's key, may still count, since no observer can order it. Decided on the holder means: the answering node
//!   held both the move's actor and the app's control actor at every look from the first that saw the ask to the one
//!   that saw it answered, so it decided the move and held the control log all the while;
//! - anything else, a repeat's receipt among them, off the holder: for each run of it under its key, on a node that
//!   didn't hold the control actor as the run began, the state of each answer of that log the node's life heard by the
//!   run's end whose ask was sent no more than 10 s before a moment of the run, on its clock, and the newest it had
//!   heard while one such answer held the window open in the run ([`window_states`]); a run on a node that held the
//!   control actor is under the holder's states. A move none of whose runs was within the window of an answer's ask
//!   breaks this: it was decided past its window. A request a node's request handler answered itself is a run of that node that
//!   begins and ends at once.
//!
//! The move holds if the one authorizer, asked as its machine asks it, says what the client heard under some state in that
//! range: lets it through for an applied move, its receipt, or a move refused only after the policy let it through (by
//! its step, or by a child or key another record holds, or claims it needs, which production's `decide` reaches only
//! once its first ask of the policy permits), and refuses it for one the policy refused. It is asked by production's
//! own code through inv_authz's `Asked`: `move_of` of the request the client sent, `asked_first` before its step on the
//! record as its actor's log stood at the position the reply names, and where that lets it through, the step and each
//! write's `PolicyRequest::for_write` through `authorize`, under `grants_in` of the prefix, at the clock with no
//! skew at the look that first saw its answer. A repeat's receipt (`Replayed`) is judged as its first commit is: that
//! commit came of some ask under the same key, sent no earlier than the client's first ask under it (quiet.rs asks the
//! storm's unanswered asks again under their own keys), and decided before this answer, by one of the runs under that
//! key, so off the holder; it is asked as the client's first ask under that key asked it, under the bundle the commit
//! at the position it names ran under, which a deploy since may have changed (S-COMMIT-03 matches a repeat as asked).
//!
//! A log a look can't read is put off, never skipped (decision 191 (n)). A move is kept, and judged again at every
//! later look, while a log it needs: doesn't read, whatever failed, or sits on a disk a fault changed where it sat; is
//! shown and short of what the move needs (a control log shorter than the changes the client heard committed before it,
//! or the holder's copy of its actor's log short of the position its reply names); or is shown by no node (none holds
//! the actor while the bucket holds some of its log, or the one that holds it shows no log of it now, as while a
//! handler has its database open). Its actor's log is read from the node that decided it, where that is known, or else
//! the one holding it now, and from no other node's copy, which a replaced holder's never-confirmed commit can make
//! differ at the same position. The run's end (`at_the_end`) judges once more, and a move still kept then breaks this,
//! but for the one class below. At the end, a log no node holds while the bucket holds some of it, its actor's or its
//! app's control log, is read as the bucket's files rebuilt it (`Snapshot::rebuilt`): by temperd's own harness reader
//! (`restorable_rows`), the one the audit's look after the quiet phase reads, not production's restore path; a move
//! judged so is counted. A read that fails on a lock a handler's panic poisoned breaks it at once. A control log no
//! node holds and the bucket holds none of is empty, as an app's whose control actor never committed.
//!
//! It fails closed (the lead's ruling, 11 November): a move it takes up and can never judge breaks it. Each of these
//! signals something wrong: a reply that doesn't read as a move's, an actor in no scope, an actor of no app the storm
//! loaded, no look having seen when it was sent, a request of which production's `move_of` makes no move, a write in a
//! form this file doesn't judge (a move under an If-Match or pinned to a bundle, or one with claims granted; a move
//! asked of its record's set, as a node's shell asks one, is judged as the move it asks, `Heard::the_move`), or a
//! control actor's request sent to an actor that is no app's control actor. One more breaks though it can be right: an
//! actor's log holding a record other than the move's own, as an entity group's children share their parent's actor (a
//! guard's read of another record is the kernel's own, as for inv_authz); the storm's apps make none, and an app with
//! child records joins the storm only with a way to judge them here. The classes it leaves out, and why:
//! - an ask with no answer: nothing was heard of a decision, so there is nothing to hold to the authorizer;
//! - a move that stopped before its key was looked up (`BeforeItsKey`: its node hadn't heard its app's grants, held no
//!   bundle, or couldn't read the log; DST-FINDINGS 185): it decided nothing;
//! - a read, a page of a record's history, or an ask about a move (`Asks::of` reads it as changing nothing): this file
//!   judges moves, and a read's decision under the grants is the read authorizer's; no invariant judges that yet, a gap;
//! - a request a control actor was asked: a give or a take is decided under the grants at that log's own position
//!   (S-POLICY-09), which the holder's rule here could judge, and doesn't yet, a gap; the storm's grant step asks
//!   them (`Run::a_grant`), so this gap is drawn;
//! - a move to a platform actor, outside any app (the cluster's own log): no app's control log holds grants over it;
//! - a move refused for any other reason (an undeclared action, an invalid id, bad input, a record not there, a
//!   dispatch's transient failure, an engine error, no key, a key in conflict, a record moved): each may come before
//!   the policy decides (`policy_first`), or of no decision of it, and the reply doesn't say which, so what the policy
//!   said is not known. Every reason production has is placed, as refused by the policy, let through by it, or this,
//!   with no catch-all (`by_the_policy`), so a reason production adds doesn't compile until it is placed;
//! - a move whose actor's log, read where it would be judged, starts past 0 at its one checkpoint (a record actor's,
//!   S-LOG-10): that checkpoint took out the rows the record's state at the reply's position is rebuilt from here, so
//!   it is counted by name (`taken_out`), never judged on part of its log. It counts only where the store that log is
//!   read from holds `checkpoint/P` for the log's first position P and no other checkpoint row (`starts_at_its_checkpoint`,
//!   inv_no_gap's `view_starts_at`); a log past 0 with no such checkpoint is read as before. (t-v2-actor-db-cap.)
//! - at the run's end, a move first taken up at the end look or the one before it, whose logs no node shows then, and
//!   which no look found failed to read or shown short: a log no node shows is no failed read, and no later look comes
//!   to read it (the schedules end right after their last ask, with no quiet phase).
//!
//! Nothing yet asks a floor of what it judged. The seed's report says how many moves it judged under a policy that
//! reads a grant (`judged`), the one kind a state of a control log can decide otherwise than another, and beside them
//! how many it judged in all.
//!
//! It names S-POLICY-04 in `covers`, on the plant plants/S-POLICY-04/a-grants-window-four-times-as-long.patch
//! (plantwriter-7d's: a node decides under the grants it last adopted for up to 40 s from that answer's ask), which it
//! catches on the tenants and sign-in storm (`tenants_and_sign_in_hold_through_a_storm`, decision 208's storm 4), each
//! time as a move decided past its window (scenarios/suite/RED.md). That storm is the one whose app reads a grant: its
//! ledger's policy decides every move of an entry by a grant, its post by the clerk role, which that storm's grant step
//! gives and takes, so a state of a control log can decide a post otherwise than another. The other storms' grant
//! steps give and take grants no policy of theirs reads (an approver, or a role no app declares, which is refused), so
//! there every state answers alike. A grants change not followed (`AdoptedGrants::heard` keeping a life's first
//! answer while the later ones keep its window open) is caught on no seed there yet, since its nodes rarely hear a
//! changed grant within one life: that plant is kept in the records, run/logs/storms/plants-7d/, until a storm reaches
//! it. Reds from open cases of DST-FINDINGS 181 and 179 are to be expected there, true ones against SPEC's words: a
//! move decided by its actor's holder, whose grants only requests that come in at its own authorizer refresh; an ask with no
//! answer, which leaves a node on its older grants for another `GRANTS_ASK_AGAIN`; on the control actor's
//! holder, an ask before a request that finds no answer (179's case 2), and a node that took the control actor over and
//! has confirmed no commit of it in this life, which asks only on 181's 10 s (179's case 6).
//!
//! check = "tenants_and_sign_in_hold_through_a_storm"
//! invariant = "grants_reach_in_time"
//! covers = ["S-POLICY-04"] owner = "storm-tenants"
//! route = "dst"
//!
//! Known gaps, beside inv_authz's own (its fold of a log, `now` taken at the look): a change whose ask was never
//! answered, committed and adopted by the deciding node, and not yet in the log its holder serves when the move is
//! judged (a holder that took it over and has not restored it yet, or lost it with its disk), is judged as if it never
//! was; and a change written again otherwise after such a loss is judged by what was written later. At the run's end, a
//! move whose deciding node no longer shows its log that far is judged under the bucket's commit at the position its
//! reply names: if the deciding node's own commit there never reached the bucket and a later holder's commit took that
//! position, that is not the state the move was decided on, and the reply names only the position, so nothing here can
//! tell the two apart.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::inv_authz::{Asked, heard_committed};
use super::inv_no_gap::view_starts_at;
use super::invariant::{
    Broken, CHECKPOINT_ROWS, Heard, Invariant, LogUnread, Observed, REPEATS_JUDGED, RunStarted, Sees, Snapshot, SpecId,
    TRIM_WAIT_ROWS, checkpoints_and_waits, control_of, plain_move,
};

use temper_kernel::asks::Asks;
use temper_kernel::commit::{CommitKey, CommitRecord, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::control::{ControlReply, ControlRequest, grants_in};
use temper_kernel::grants::{AdoptedGrants, reads_grants};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::{Event, GrantsHeard};

/// The SPEC IDs this invariant covers, each on a plant it catches within the checks' seeds (the doc above).
pub const fn covers() -> &'static [SpecId] {
    &["S-POLICY-04"]
}

/// The actors each node held at one look, by their runtime names, as the look gives them (`Sees::holding`): only whether
/// a node holds an actor is ever asked of them.
type HeldAt = BTreeMap<u64, Vec<String>>;

/// How many moves were judged, by what the client heard of each, and how many of them under a policy that reads a grant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reached {
    pub permitted: u64,
    pub refused: u64,
    pub under_grants: u64,
    /// Of those, repeats' receipts, each judged as its first commit is, under the bundle that commit ran under.
    pub repeats: u64,
    /// Of those, judged at the run's end with a log they need held by no node then (`unheld`).
    pub unheld_at_the_end: u64,
}

/// What this keeps between looks, each by the clock with no skew.
#[derive(Debug, Default)]
struct Watched {
    /// How many of the client's finished asks have been looked at: they are only ever added to (`HeardLog`).
    looked: usize,
    /// For each finished ask looked at, by its id: the time of the look that first saw it end, which it ended no later
    /// than.
    ended_by: BTreeMap<u64, u64>,
    /// For each ask going on, by its id: the nodes that held its actor, and those that held both it and its app's
    /// control actor, at every look from the first that saw it going on; none before any look did.
    steady: BTreeMap<u64, Steady>,
    /// How many looks there have been.
    looks: u64,
    /// How many moves were counted, not judged, as their actor's log starts at a checkpoint past the rows their record's
    /// state is rebuilt from (S-LOG-10). Added for t-v2-actor-db-cap.
    taken_out: u64,
    /// Each move taken up and not yet judged: why not, at the last look that tried, and whether any look found a read
    /// it needs failed (a failed read is put off, never skipped: it breaks this at the run's end, however the log
    /// shows).
    pending: Vec<(Decided, Wait)>,
    judged: Reached,
    /// The key each finished ask and each run was sent under, read once ([`Keys`]).
    keys: Keys,
}

/// The key each finished ask (`Sees::heard`) and each run (`Sees::runs`) was sent under, as `key_of` reads it from its
/// body, in their order, each decoded once a run. Both are only ever added to, and an ask's or a run's body never
/// changes once it is there (storm.rs sets only a run's end), so the keys of the first of them are those read at an
/// earlier look, and a look decodes only the bodies past those. Added for t-v2-judge-decodes-only-new-rows: every look
/// decoded every ask's body and every run's again, for each move it judged (`key_of` through `plain_move`), and on
/// every_cap_holds_under_small_caps seed 69 the storm's judge spent much of its time there.
#[derive(Debug, Default)]
struct Keys {
    heard: Vec<Option<String>>,
    runs: Vec<Option<String>>,
}

impl Keys {
    /// The keys of the asks and the runs this look sees, those read before kept.
    fn read(&mut self, seen: &dyn Sees) {
        let (heard, runs) = (seen.heard(), seen.runs());
        let new_heard = heard.get(self.heard.len()..).unwrap_or_default();
        self.heard.extend(new_heard.iter().map(|one| key_of(&one.body)));
        let new_runs = runs.get(self.runs.len()..).unwrap_or_default();
        self.runs.extend(new_runs.iter().map(|run| key_of(&run.body)));
    }

    /// The key the ask at this place of `Sees::sent` was sent under: a finished ask's as read, and one going on, which
    /// is past them, read now.
    fn of_sent(&self, at: usize, one: &Heard) -> Option<String> {
        match self.heard.get(at) {
            Some(key) => key.clone(),
            None => key_of(&one.body),
        }
    }
}

/// The nodes that held an ask's actor at every look so far, and those that held its app's control actor too.
#[derive(Clone, Debug, Default)]
struct Steady {
    actor: BTreeSet<u64>,
    both: BTreeSet<u64>,
}

impl Steady {
    /// What each node holds now, kept to the nodes that held it at every look before.
    fn now(held: &HeldAt, actor: &str, before: Option<&Self>) -> Self {
        let actor_now = holders(held, actor);
        let both_now: BTreeSet<u64> = control_of(actor)
            .map(|control| holders(held, &control).intersection(&actor_now).copied().collect())
            .unwrap_or_default();
        match before {
            None => Self {
                actor: actor_now,
                both: both_now,
            },
            Some(before) => Self {
                actor: before.actor.intersection(&actor_now).copied().collect(),
                both: before.both.intersection(&both_now).copied().collect(),
            },
        }
    }
}

/// The nodes that hold this actor.
fn holders(held: &HeldAt, actor: &str) -> BTreeSet<u64> {
    let holding = held
        .iter()
        .filter(|(_, actors)| actors.iter().any(|held| held == actor));
    holding.map(|(node, _)| *node).collect()
}

/// Each change of an app's grants reaches every move of it in its window, and none before it (the doc above).
#[derive(Debug, Default)]
pub struct GrantsReachInTime {
    watched: RefCell<Watched>,
}

impl Invariant for GrantsReachInTime {
    fn name(&self) -> &'static str {
        "grants_reach_in_time"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen, None).map_err(|what| self.broken(what))
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen, Some(seen)).map_err(|what| self.broken(what))?;
        let watched = self
            .watched
            .try_borrow_mut()
            .map_err(|_| self.broken("this check's state is already in use by another look".to_owned()))?;
        // What no node shows at the run's end, of a move first taken up at the end look or the one before, which no
        // look found failed to read or shown short, is the one class left unjudged here: no later look comes for it.
        let kept: Vec<&(Decided, Wait)> = watched
            .pending
            .iter()
            .filter(|(decided, wait)| {
                let late = decided.taken_at.saturating_add(1) >= watched.looks;
                wait.stuck || wait.kind != Unread::NotShown || !late
            })
            .collect();
        match kept.first() {
            Some((decided, wait)) => Err(self.broken(format!(
                "{} answered by node {} ({} by {:?}) was never judged before the run's end: {} ({} move(s) unjudged \
                 in all)",
                decided.actor,
                decided.node,
                decided.request.action.as_str(),
                decided.request.principal,
                wait.why,
                kept.len(),
            ))),
            None => Ok(()),
        }
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(watched) = self.watched.try_borrow() else {
            return vec![];
        };
        vec![
            ("moves under a policy that reads a grant", watched.judged.under_grants),
            (REPEATS_JUDGED, watched.judged.repeats),
        ]
    }
    fn counted(&self) -> Option<String> {
        let watched = self.watched.try_borrow().ok()?;
        let Reached { permitted, refused, .. } = watched.judged;
        let at_the_end = watched.judged.unheld_at_the_end;
        Some(format!(
            "{} moves judged in all ({permitted} let through by the policy, {refused} refused by it; \
             {at_the_end} of them at the run's end with a log no node held then): a move under a policy that \
             reads no grant is decided alike under every state of its control log; counted, not judged: {} move(s) \
             whose actor's log a checkpoint took out before the position its reply names",
            permitted.saturating_add(refused),
            watched.taken_out
        ))
    }
}

impl GrantsReachInTime {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each move the client heard since the last, and each one kept, judged where it can be; at the run's
    /// end, with the bucket's files as they rebuilt each log then.
    fn look(&self, seen: &dyn Sees, bucket: Option<&Snapshot>) -> Result<(), String> {
        let now = seen.wall_ms();
        let holding: HeldAt = seen
            .nodes()
            .into_iter()
            .map(|node| (node, seen.holding(node)))
            .collect();
        let mut watched = self
            .watched
            .try_borrow_mut()
            .map_err(|_| "this check's state is already in use by another look".to_owned())?;
        watched.looks = watched.looks.saturating_add(1);
        watched.keys.read(seen);
        let heard = seen.heard();
        let sent = seen.sent();
        let mut asked: Vec<(Decided, bool)> = std::mem::take(&mut watched.pending)
            .into_iter()
            .map(|(decided, wait)| (decided, wait.stuck))
            .collect();
        for one in heard.iter().skip(watched.looked) {
            watched.ended_by.insert(one.id, now);
            // It was answered before this look, and decided before that.
            let steady = watched
                .steady
                .remove(&one.id)
                .map(|so_far| Steady::now(&holding, &one.actor, Some(&so_far)))
                .unwrap_or_default();
            if let TakenUp::Yes(decided) = taken_up(now, one, heard, &steady)? {
                let mut decided = *decided;
                decided.taken_at = watched.looks;
                decided.answered_by = seen.transition();
                asked.push((decided, false));
            }
        }
        watched.looked = heard.len();
        for (decided, stuck_before) in asked {
            match judge(seen, &decided, &holding, &watched, bucket)? {
                Verdict::Holds => {
                    let count = if decided.permitted {
                        &mut watched.judged.permitted
                    } else {
                        &mut watched.judged.refused
                    };
                    *count = count.saturating_add(1);
                    if decided.receipt.is_some() {
                        watched.judged.repeats = watched.judged.repeats.saturating_add(1);
                    }
                    if seen
                        .app_served(&decided.actor)
                        .is_some_and(|app| reads_grants(&app.policy))
                    {
                        watched.judged.under_grants = watched.judged.under_grants.saturating_add(1);
                    }
                    if bucket.is_some() && unheld(seen, &holding, &decided) {
                        watched.judged.unheld_at_the_end = watched.judged.unheld_at_the_end.saturating_add(1);
                    }
                }
                Verdict::NotYet(kind, why) => {
                    let stuck = stuck_before || kind != Unread::NotShown;
                    watched.pending.push((decided, Wait { why, kind, stuck }));
                }
                Verdict::TakenOut => watched.taken_out = watched.taken_out.saturating_add(1),
            }
        }
        // For each ask going on now, who holds what is kept.
        for going in sent.get(heard.len()..).unwrap_or_default() {
            let steady = Steady::now(&holding, &going.actor, watched.steady.get(&going.id));
            watched.steady.insert(going.id, steady);
        }
        Ok(())
    }
}

/// Which states of the control log a move is judged under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    /// Decided on the control actor's holder: under every change heard committed before it was sent.
    OnTheHolder,
    /// Decided anywhere else: under what the node of a run of it had heard of the control log as the run began, within
    /// the window on that node's own monotonic clock ([`window_states`]).
    Elsewhere,
}

/// A move its client heard decided by the policy, as it heard it, kept as plain data until it is judged.
#[derive(Clone, Debug)]
struct Decided {
    /// The moment its end was heard (`Heard::ended_at`).
    ended_at: usize,
    /// The client's first ask under its key, by its id and the moment it was sent: its own, but for a receipt.
    first: (u64, usize),
    /// The node that answered it.
    node: u64,
    actor: String,
    request: MoveRequest,
    /// The last position of the actor's log it was decided on, if the log held any.
    decided_on: Option<u64>,
    /// The position a repeat's receipt names, whose commit's bundle it is judged under.
    receipt: Option<u64>,
    /// Let through by the policy (applied, a repeat's first receipt, or refused after the policy let it through, by its
    /// step or what came after it), or refused by the policy.
    permitted: bool,
    /// The answering node held the move's actor at every look of its ask, so its log there is the one the move was
    /// decided on.
    decided_here: bool,
    rule: Rule,
    /// The clock with no skew at the look that first saw its answer, which its move is asked at.
    now_ms: u64,
    /// The look that took it up, counted from the run's first, and the run's transition then: what decided it did so by
    /// then.
    taken_at: u64,
    answered_by: usize,
}

/// What a look makes of one finished ask.
enum TakenUp {
    /// A move the policy decided, to judge.
    Yes(Box<Decided>),
    /// One of the classes the doc above leaves out.
    No,
}

/// This ask, if it is a move its client heard committed, or refused by the policy, with the rule its ask's looks put it
/// under; `Err` where it is a move this can never judge.
fn taken_up(now_ms: u64, heard: &Heard, all: &[Heard], steady: &Steady) -> Result<TakenUp, String> {
    let Some(Event::Answered { node, reply, .. }) = &heard.ended else {
        return Ok(TakenUp::No);
    };
    let never = |why: &str| {
        format!(
            "{} answered by node {node}: {why}, so it can never be judged",
            heard.actor
        )
    };
    if Asks::of(&heard.body) == Asks::Nothing {
        return Ok(TakenUp::No);
    }
    if ControlRequest::from_bytes(&heard.body).is_ok() {
        if control_of(&heard.actor).as_deref() == Some(heard.actor.as_str()) {
            return Ok(TakenUp::No);
        }
        return Err(never(
            "it is a control actor's request, sent to an actor that is no app's control actor",
        ));
    }
    match mint_running(&heard.actor) {
        Ok(RunningScope::Actor(_)) => {}
        Ok(RunningScope::PlatformLog(_)) => return Ok(TakenUp::No),
        // The cluster's own log, a platform actor outside any app, which the doc above leaves out by name: its name
        // names no tenant, so `mint_running` reads no scope in it.
        Err(_) if heard.actor == CLUSTER_LOG => return Ok(TakenUp::No),
        Err(_) => return Err(never("its actor is in no scope")),
    }
    let Some(request) = heard.the_move() else {
        return Err(never("it is a write in a form this file doesn't judge"));
    };
    let Ok(said) = MoveReply::reflecting(reply) else {
        return Err(never("its reply doesn't read as a move's"));
    };
    let receipt = if let (MoveReply::Replayed { position }, _) = &said {
        Some(*position)
    } else {
        None
    };
    let (permitted, replayed, decided_on) = match said {
        (MoveReply::Applied { position }, _) => (true, false, position.checked_sub(1)),
        (MoveReply::Replayed { position }, _) => (true, true, position.checked_sub(1)),
        (MoveReply::Refused { reason }, decided_on) => match by_the_policy(&reason) {
            ByThePolicy::Refused => (false, false, decided_on),
            ByThePolicy::LetThrough => (true, false, decided_on),
            ByThePolicy::NotKnown => return Ok(TakenUp::No),
        },
        // A move that stopped before its key was looked up decided nothing (DST-FINDINGS 185).
        (MoveReply::BeforeItsKey { .. }, _) => return Ok(TakenUp::No),
    };
    // A receipt's commit came of some ask under its key, sent no earlier than the client's first under it.
    let own = (heard.id, heard.sent_at);
    let first_ask = if replayed {
        let under_it =
            |one: &&Heard| one.actor == heard.actor && one.the_move().is_some_and(|asked| asked.key == request.key);
        all.iter()
            .filter(under_it)
            .min_by_key(|one| one.sent_at)
            .filter(|one| one.sent_at < own.1)
    } else {
        None
    };
    let first = first_ask.map_or(own, |one| (one.id, one.sent_at));
    // A repeat is judged as its first commit is: as the client's first ask under its key asked it, the same write as
    // asked (S-COMMIT-03), which a deploy since may no longer take as this one was sent.
    let request = first_ask.and_then(Heard::the_move).unwrap_or(request);
    let Some(ended_at) = heard.ended_at else {
        return Err(never("it finished with no moment its end was heard"));
    };
    let decided_here = !replayed && steady.actor.contains(node);
    let rule = if decided_here && steady.both.contains(node) {
        Rule::OnTheHolder
    } else {
        Rule::Elsewhere
    };
    Ok(TakenUp::Yes(Box::new(Decided {
        ended_at,
        first,
        node: *node,
        actor: heard.actor.clone(),
        request,
        decided_on,
        receipt,
        permitted,
        decided_here,
        rule,
        now_ms,
        taken_at: 0,
        answered_by: 0,
    })))
}

/// What a refusal for this reason says of the policy's decision. Every reason is named, with no catch-all, so one
/// production adds can't pass unjudged: it doesn't compile until it is placed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ByThePolicy {
    /// The policy refused it.
    Refused,
    /// Refused only after the policy let it through: production's `decide` asks the policy first (`policy_first`), and
    /// these come only of the step after it (the record's status, a guard, a record that exists or doesn't, a child, a
    /// rule, an effect, a step that could not run) or of what follows a step the authorizer let through (a child held by
    /// another actor, a key another record holds, claims the move needs).
    LetThrough,
    /// Not known: it may come before the policy decides, or of no decision of it.
    NotKnown,
}

fn by_the_policy(reason: &RefusedFor) -> ByThePolicy {
    match reason {
        RefusedFor::PolicyRefused => ByThePolicy::Refused,
        RefusedFor::RecordExists
        | RefusedFor::WrongStatus
        | RefusedFor::Guard { .. }
        | RefusedFor::NoSuchChild { .. }
        | RefusedFor::ChildExists { .. }
        | RefusedFor::RuleBroken { .. }
        | RefusedFor::RuleUnreadable { .. }
        | RefusedFor::EffectCannotApply { .. }
        | RefusedFor::CouldNotRun { .. }
        | RefusedFor::ChildOfAnother { .. }
        | RefusedFor::KeyHeld { .. }
        | RefusedFor::NeedsClaims { .. } => ByThePolicy::LetThrough,
        RefusedFor::UndeclaredAction
        | RefusedFor::AppHeld
        | RefusedFor::InvalidId
        | RefusedFor::BadInput { .. }
        | RefusedFor::NoSuchRecord
        | RefusedFor::DispatchTransient
        | RefusedFor::EngineError { .. }
        | RefusedFor::NoKey
        | RefusedFor::KeyConflict
        | RefusedFor::RecordMoved => ByThePolicy::NotKnown,
    }
}

/// Why a move waits for a later look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unread {
    /// A read it needs failed, or sits on a disk a fault changed where it sat.
    Failed,
    /// A log it needs is shown, and short of what the move needs: behind what the client heard committed, or of the
    /// position the reply names.
    Behind,
    /// No node shows a log it needs: none holds the actor, or the one that does shows no log of it now, as while a
    /// handler has its database open.
    NotShown,
}

/// What a kept move waits on.
#[derive(Clone, Debug)]
struct Wait {
    why: String,
    kind: Unread,
    /// A look found a read it needs failed, or a log it needs shown and short.
    stuck: bool,
}

/// What one look can say of one move.
enum Verdict {
    /// The authorizer says what the client heard under one of the states it may have been decided under.
    Holds,
    /// What it needs can't be read now, or isn't served as far as it needs: a later look judges it again.
    NotYet(Unread, String),
    /// Its actor's log starts at its one checkpoint, which took out the rows its record's state is rebuilt from: counted,
    /// not judged (S-LOG-10, t-v2-actor-db-cap).
    TakenOut,
}

/// The move's actor's log as `record_log` reads it: through the position the move was decided on, or starting at its
/// one checkpoint (`TakenOut`), or why a later look must read it again.
enum RecordLog {
    Through(Vec<CommitRecord>),
    TakenOut,
    NotYet(Unread, String),
}

/// A log as a look reads it: its commits, or why a later look must read it again; `Err` where the read breaks this.
type Read = Result<Result<Vec<CommitRecord>, (Unread, String)>, String>;

/// This node's log of this actor as it serves it, its commits only, or why not now: the read failed (a read that
/// met what the node's process never wrote among them), or the node shows none; `Err` where the read failed on a
/// lock a handler's panic poisoned, or a row doesn't decode.
fn served(seen: &dyn Sees, node: u64, actor: &str) -> Read {
    let rows = match seen.log_rows(node, actor) {
        Ok(Some(rows)) => rows,
        Ok(None) => {
            let why = format!("{actor} on node {node}: that node shows no log of it now");
            return Ok(Err((Unread::NotShown, why)));
        }
        Err(LogUnread::Poisoned(why)) => return Err(why),
        Err(LogUnread::Failed(why)) => return Ok(Err((Unread::Failed, why))),
    };
    let mut log = vec![];
    for (_, row) in rows.iter() {
        let commit = CommitRecord::from_row(row)
            .map_err(|why| format!("{actor} on node {node}: a row of its log does not read: {why:?}"))?;
        log.push(commit);
    }
    Ok(Ok(log))
}

/// This actor's log as the node holding it now serves it, or with none holding it, empty if the bucket holds none of
/// its changes, and at the run's end as the bucket's files rebuilt it if it holds some (`confirmed`); or why not now:
/// the node holding it shows none, or before the end, the bucket holds some of a log no node holds, since a copy
/// another node serves may be short of it.
fn held_log(seen: &dyn Sees, held_now: &HeldAt, actor: &str, bucket: Option<&Snapshot>) -> Read {
    if let Some((&node, _)) = held_now
        .iter()
        .find(|(_, actors)| actors.iter().any(|held| held == actor))
    {
        return served(seen, node, actor);
    }
    match bucket {
        _ if !seen.stored(actor) => Ok(Ok(vec![])),
        Some(bucket) => confirmed(bucket, actor),
        None => Ok(Err((
            Unread::NotShown,
            format!("{actor}: no node holds it, and the bucket holds some of its log"),
        ))),
    }
}

/// This actor's log as the bucket's files rebuilt it for the run's end (`Snapshot::rebuilt`), its commits only: by
/// temperd's own harness reader (`restorable_rows`), as the audit's look after the quiet phase reads it. Why not, where
/// the files rebuild no log yet or don't read; `Err` where a row doesn't decode.
fn confirmed(bucket: &Snapshot, actor: &str) -> Read {
    let rows = match bucket.rebuilt(actor) {
        Ok(Some(rows)) => rows,
        Ok(None) => {
            let why = format!("{actor}: the bucket's files rebuild no log of it");
            return Ok(Err((Unread::NotShown, why)));
        }
        Err(why) => return Ok(Err((Unread::Failed, why))),
    };
    let mut log = vec![];
    for (_, row) in rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX)) {
        let commit = CommitRecord::from_row(row)
            .map_err(|why| format!("{actor} in the bucket: a row of its log does not read: {why:?}"))?;
        log.push(commit);
    }
    Ok(Ok(log))
}

/// Whether no node holds this actor now while the bucket holds some of its log.
fn unheld_now(seen: &dyn Sees, held_now: &HeldAt, actor: &str) -> bool {
    holders(held_now, actor).is_empty() && seen.stored(actor)
}

/// Whether a log this move is judged on, its actor's or its app's control actor's, is held by no node now while the
/// bucket holds some of it.
fn unheld(seen: &dyn Sees, held_now: &HeldAt, decided: &Decided) -> bool {
    let control = control_of(&decided.actor);
    unheld_now(seen, held_now, &decided.actor) || control.is_some_and(|control| unheld_now(seen, held_now, &control))
}

/// The move's actor's log through the last position it was decided on, from the node that decided it, where that is
/// known, or else the one holding it now: no other node's copy, which a replaced holder's never-confirmed commit can
/// make differ at that position. At the run's end, with no node holding it, as the bucket's files rebuilt it
/// (`confirmed`). Why not now, where none of those serves it that far.
fn record_log(
    seen: &dyn Sees,
    decided: &Decided,
    held_now: &HeldAt,
    last: u64,
    bucket: Option<&Snapshot>,
) -> Result<RecordLog, String> {
    let mut nodes: Vec<u64> = vec![];
    if decided.decided_here {
        nodes.push(decided.node);
    }
    nodes.extend(holders(held_now, &decided.actor));
    let mut looked = BTreeSet::new();
    let mut unread: Option<(Unread, String)> = None;
    let from_nodes = nodes.into_iter().filter(|node| looked.insert(*node)).map(|node| {
        let read = served(seen, node, &decided.actor);
        (format!("on node {node}"), read, Store::Node(node))
    });
    let from_the_bucket = bucket
        .filter(|_| unheld_now(seen, held_now, &decided.actor))
        .into_iter()
        .map(|bucket| {
            let read = confirmed(bucket, &decided.actor);
            ("in the bucket".to_owned(), read, Store::Bucket(bucket))
        });
    let mut taken_out = false;
    for (place, read, store) in from_nodes.chain(from_the_bucket) {
        let unread_here = match read? {
            Ok(log) if starts_at_its_checkpoint(seen, store, &decided.actor, &log)? => {
                taken_out = true;
                continue;
            }
            Ok(log) if log.iter().any(|commit| commit.position == last) => {
                return Ok(RecordLog::Through(
                    log.into_iter().filter(|commit| commit.position <= last).collect(),
                ));
            }
            Ok(_) => {
                let why = format!(
                    "{}'s log {place} doesn't reach position {last}, which its reply names",
                    decided.actor
                );
                (Unread::Behind, why)
            }
            Err(why) => why,
        };
        // A failed read outranks a short log, which outranks a log not shown, in what the move is kept for.
        let rank = |kind: Unread| match kind {
            Unread::Failed => 2,
            Unread::Behind => 1,
            Unread::NotShown => 0,
        };
        if unread
            .as_ref()
            .is_none_or(|(kind, _)| rank(unread_here.0) > rank(*kind))
        {
            unread = Some(unread_here);
        }
    }
    if taken_out {
        return Ok(RecordLog::TakenOut);
    }
    let why = format!(
        "no node that decided or holds {} shows its log as far as position {last}, which its reply names",
        decided.actor
    );
    let (kind, why) = unread.unwrap_or((Unread::NotShown, why));
    Ok(RecordLog::NotYet(kind, why))
}

/// Where a log `record_log` read is kept: a node's store, or the bucket's files as they rebuilt it at the run's end.
#[derive(Clone, Copy)]
enum Store<'a> {
    Node(u64),
    Bucket(&'a Snapshot),
}

/// Whether this log of a record actor starts past 0 at its one checkpoint: its first commit is at P past 0, and the store
/// it was read from holds `checkpoint/P` and no other checkpoint row (S-LOG-10; inv_no_gap's `view_starts_at`, which
/// gives an app's index's rule for its own log). A checkpoint read that fails is no such start, so the log is read as
/// before; one that fails on a lock a handler's panic poisoned breaks this. Added for t-v2-actor-db-cap.
fn starts_at_its_checkpoint(
    seen: &dyn Sees,
    store: Store<'_>,
    actor: &str,
    log: &[CommitRecord],
) -> Result<bool, String> {
    let Some(first) = log.first().map(|first| first.position).filter(|first| *first != 0) else {
        return Ok(false);
    };
    let checkpoints: Vec<Vec<u8>> = match store {
        Store::Node(node) => match checkpoints_and_waits(seen, (node, actor)) {
            Ok(keys) => keys.unwrap_or_default(),
            Err(LogUnread::Poisoned(why)) => return Err(why),
            Err(LogUnread::Failed(_)) => return Ok(false),
        },
        Store::Bucket(bucket) => match bucket.rebuilt(actor) {
            Ok(Some(rows)) => rows
                .into_iter()
                .map(|(key, _)| key)
                .filter(|key| key.starts_with(CHECKPOINT_ROWS) || key.starts_with(TRIM_WAIT_ROWS))
                .collect(),
            Ok(None) | Err(_) => return Ok(false),
        },
    };
    Ok(view_starts_at(actor, log, &checkpoints) == Ok(first))
}

/// S-POLICY-04's window until the barrier, 10 s (decision 178), the judge's own number and not production's
/// `GRANTS_ASK_AGAIN`, so a change to that bound shows here as a break, not as a judge moved with it.
const WINDOW_MS: u64 = 10_000;

/// The states of the control log, as prefix lengths, a move decided off its holder may have been decided under. For
/// each run of it (`Sees::runs`, under its key, from its first ask's send, that moment included, to its end), on a node
/// that didn't hold the control actor as it began: each answer of that log the node's life heard by the run's end (by
/// the look that saw its move answered, for a run not seen to finish) whose ask was sent no more than `WINDOW_MS`
/// before some moment of the run on that node's own monotonic clock, at or after its hearing, and, while one such
/// whole answer holds the window open (from the later of the run's start and its hearing to the earlier of the run's
/// end and `WINDOW_MS` after its ask), the newest the node had heard by then and by each answer it heard in that time,
/// so no state it adopted outside that time counts. That is decision 200's window, counted from the
/// ask the answer answered (decision 210), held with production's `<=` and no allowance; a run reads its clock
/// somewhere in its span, so the whole span counts. An answer short of a change of that log its client heard committed
/// before its ask was sent (`Sees::control_commits`) is no state it may be decided under. On the run's clock the rule
/// is the same, less the pauses the simulator put on the node; across a pause it is not held on the run's clock
/// (decisions 141, 178, 210). A run on a node that held the control actor as it began is under the holder's rule, every
/// state from `on_the_holder`. `Err`, a break, where no run of it was within the window of a whole answer's ask, and
/// where no run of it began on any node.
fn window_states(
    seen: &dyn Sees,
    decided: &Decided,
    control: &str,
    on_the_holder: std::ops::RangeInclusive<usize>,
    keys: &Keys,
) -> Result<BTreeSet<usize>, String> {
    let under_its_key = |(run, key): &(&RunStarted, &Option<String>)| {
        run.actor == decided.actor
            && key.as_deref() == Some(decided.request.key.as_str())
            && run.after >= decided.first.1
            && run.after <= decided.ended_at
    };
    // Each run with its key as `Keys` read it: the look read the key of every run it sees (`Keys::read`).
    let runs: Vec<&RunStarted> = seen
        .runs()
        .iter()
        .zip(&keys.runs)
        .filter(under_its_key)
        .map(|(run, _)| run)
        .collect();
    let position = |one: &GrantsHeard| match ControlReply::from_bytes(one.reply.as_deref()?) {
        Ok(ControlReply::Grants { position, .. }) => usize::try_from(position).ok(),
        _ => None,
    };
    // What the client heard committed of the control log before this transition, as the shortest prefix holding it.
    let committed_before = |at: usize| {
        let heard = seen
            .control_commits()
            .iter()
            .filter(|(of, heard_at, _)| of == control && *heard_at < at);
        heard
            .map(|(_, _, at)| usize::try_from(*at).unwrap_or(usize::MAX).saturating_add(1))
            .max()
            .unwrap_or(0)
    };
    let mut states = BTreeSet::new();
    let (mut past, mut short_of) = (vec![], vec![]);
    for run in &runs {
        if run.held_its_control {
            states.extend(on_the_holder.clone());
            continue;
        }
        // A run seen to finish ends there; one not seen to, by the look that saw its move answered.
        let end_at = run.ended.map_or(decided.answered_by, |(_, at)| at);
        let end_mono = run.ended.map_or(u64::MAX, |(mono_ms, _)| mono_ms);
        let of_its_life = |one: &&GrantsHeard| {
            one.node == run.node && one.life == run.life && one.control == control && one.transition <= end_at
        };
        let answers: Vec<(&GrantsHeard, usize)> = seen
            .grants_heard()
            .iter()
            .filter(of_its_life)
            .filter_map(|one| Some((one, position(one)?)))
            .collect();
        // Some moment of the run, at or after the answer was heard, no more than the window after its ask was sent.
        let fresh = |one: &GrantsHeard| {
            let from = run.mono_ms.max(one.mono_ms);
            from <= end_mono && from.saturating_sub(one.asked.0) <= WINDOW_MS
        };
        let in_window: Vec<&(&GrantsHeard, usize)> = answers.iter().filter(|(one, _)| fresh(one)).collect();
        // An answer short of what its client heard committed before its ask was sent is no state it may be decided
        // under: it is said, and breaks this only where no other stands.
        let (whole, short): (Vec<_>, Vec<_>) = in_window
            .iter()
            .copied()
            .partition(|(one, at)| *at >= committed_before(one.asked.1));
        for (one, at) in &short {
            let floor = committed_before(one.asked.1);
            short_of.push(format!(
                "an answer of {control} to an ask node {} sent at {} ms on its clock (transition {}) names {at} \
                 commit(s), short of the {floor} its client heard committed before that ask was sent",
                run.node, one.asked.0, one.asked.1
            ));
        }
        states.extend(whole.iter().map(|(_, at)| *at));
        if whole.is_empty() {
            let last = answers.last().map(|(one, _)| one.asked.0);
            let (node, at) = (run.node, run.mono_ms);
            past.push(format!(
                "node {node}'s run from {at} ms on its clock, its life's last answer asked at {last:?}"
            ));
        }
        // What it had adopted while a whole answer held the window open: the newest it had heard by the later of the
        // run's start and that answer's hearing, and the newest by each answer it heard from then to the earlier of the
        // run's end and the window's end after that answer's ask. None it adopted before or after counts.
        let newest_by = |t: u64| {
            answers
                .iter()
                .filter(|(one, _)| one.mono_ms <= t)
                .map(|(_, at)| *at)
                .max()
        };
        for (one, _) in &whole {
            let from = run.mono_ms.max(one.mono_ms);
            let until = end_mono.min(one.asked.0.saturating_add(WINDOW_MS));
            let later = answers
                .iter()
                .filter(|(heard, _)| heard.mono_ms > from && heard.mono_ms <= until);
            states.extend(
                newest_by(from)
                    .into_iter()
                    .chain(later.filter_map(|(heard, _)| newest_by(heard.mono_ms))),
            );
        }
    }
    if states.is_empty() {
        let why = if past.is_empty() && short_of.is_empty() {
            "no run of it began on any node".to_owned()
        } else {
            past.into_iter().chain(short_of).collect::<Vec<_>>().join("; ")
        };
        return Err(format!(
            "{} answered by node {} ({} by {:?}) was decided past its window: no run of it was within {WINDOW_MS} ms \
             on its node's monotonic clock of the ask of an answer of {control} that node's life heard that holds \
             every change its client heard committed before that ask ({why})",
            decided.actor,
            decided.node,
            decided.request.action.as_str(),
            decided.request.principal,
        ));
    }
    Ok(states)
}

/// The key a client's ask was sent under, if it is a move or a control request that commits under one.
fn key_of(body: &[u8]) -> Option<String> {
    if let Some(request) = plain_move(body) {
        return Some(request.key);
    }
    let asked = ControlRequest::from_bytes(body).ok()?;
    asked.callers_key().map(str::to_owned)
}

/// The move judged at this look, or why it can't be yet; `Err` says what broke, or why it never can be judged.
fn judge(
    seen: &dyn Sees,
    decided: &Decided,
    held_now: &HeldAt,
    watched: &Watched,
    bucket: Option<&Snapshot>,
) -> Result<Verdict, String> {
    let never = |why: &str| {
        format!(
            "{} answered by node {} ({} by {:?}): {why}, so it can never be judged",
            decided.actor,
            decided.node,
            decided.request.action.as_str(),
            decided.request.principal,
        )
    };
    let Ok(RunningScope::Actor(actor)) = mint_running(&decided.actor) else {
        return Err(never("its actor is in no app's scope"));
    };
    let (Some(app), Some(control)) = (seen.app_served(&decided.actor), control_of(&decided.actor)) else {
        return Err(never("the storm loaded no app at its place"));
    };
    // On the holder, the holder's own log; where that shows none now, the log of the node holding the control actor
    // now, the same as far as the move's states go (one holder at a position).
    let control_log = match decided.rule {
        Rule::OnTheHolder => match served(seen, decided.node, &control)? {
            Err((Unread::NotShown, _)) => held_log(seen, held_now, &control, bucket)?,
            shown => shown,
        },
        Rule::Elsewhere => held_log(seen, held_now, &control, bucket)?,
    };
    let control_log = match control_log {
        Ok(log) => log,
        Err((kind, why)) => return Ok(Verdict::NotYet(kind, why)),
    };
    // Every change the client heard committed before the move was sent: a log shorter than that is behind, so a state
    // the move was decided under may be missing from it.
    let committed = heard_committed(seen.heard(), &control, decided.first.1, &watched.ended_by);
    if control_log.len() < committed {
        let why = format!(
            "the log of {control} as served holds {} commit(s), short of the {committed} its client heard committed",
            control_log.len()
        );
        return Ok(Verdict::NotYet(Unread::Behind, why));
    }
    // A repeat's log is read through the commit its receipt names, for the bundle that commit ran under.
    let mut record_log = match decided.receipt.or(decided.decided_on) {
        None => vec![],
        Some(last) => match record_log(seen, decided, held_now, last, bucket)? {
            RecordLog::Through(log) => log,
            RecordLog::TakenOut => return Ok(Verdict::TakenOut),
            RecordLog::NotYet(kind, why) => return Ok(Verdict::NotYet(kind, why)),
        },
    };
    let app = match decided.receipt {
        None => app,
        Some(position) => {
            let Some(own) = record_log.pop().filter(|own| own.position == position) else {
                return Err(never("its log holds no commit at the position its receipt names"));
            };
            let Some(app) = seen.app_of(&own.bundle) else {
                return Err(never(
                    "the commit its receipt names ran under a bundle the storm never loaded",
                ));
            };
            app
        }
    };
    let asked = (&decided.request, decided.decided_on);
    let Some(asked) = Asked::of(app, &actor, asked, &record_log, decided.now_ms) else {
        return Err(never(
            "production's move_of makes no move of what was asked, or its actor's log holds another record than the \
             move's own",
        ));
    };
    // A control commit under a key first asked after this move ended came after it was decided, and so does every one
    // after that commit; a key asked again from before it, as the quiet phase asks, proves nothing either way.
    let sent = seen.sent();
    let after_it = |one: &&&Heard| one.sent_at > decided.ended_at;
    let keys = &watched.keys;
    let asked_before: BTreeSet<String> = sent
        .iter()
        .enumerate()
        .filter(|(_, one)| !after_it(one))
        .filter_map(|(at, one)| keys.of_sent(at, one))
        .collect();
    let asked_after: BTreeSet<String> = sent
        .iter()
        .enumerate()
        .filter(|(_, one)| after_it(one))
        .filter_map(|(at, one)| keys.of_sent(at, one))
        .filter(|key| !asked_before.contains(key))
        .collect();
    let latest = control_log
        .iter()
        .position(|commit| matches!(&commit.key, CommitKey::Caller(key) if asked_after.contains(key)))
        .unwrap_or(control_log.len())
        .max(committed);
    // A policy that reads no grant decides alike under every state of the control log, and its node follows none of
    // them, so it has no window: every state stands.
    let states = match decided.rule {
        Rule::Elsewhere if reads_grants(&app.policy) => {
            window_states(seen, decided, &control, committed..=latest, keys)?
        }
        Rule::OnTheHolder | Rule::Elsewhere => (committed..=latest).collect(),
    };
    if let Some(&beyond) = states.iter().find(|&&end| end > control_log.len()) {
        let why = format!(
            "the log of {control} as served holds {} commit(s), short of the state of {beyond} an answer of it named",
            control_log.len()
        );
        return Ok(Verdict::NotYet(Unread::Behind, why));
    }
    let as_heard = states.iter().any(|&end| {
        let grants = AdoptedGrants {
            position: u64::try_from(end).unwrap_or(u64::MAX),
            grants: grants_in(control_log.get(..end).unwrap_or_default()),
        };
        asked.refused_under(grants.authority_at(&asked.one.now)) != decided.permitted
    });
    if as_heard {
        return Ok(Verdict::Holds);
    }
    let what = if decided.permitted {
        "let through by the policy, and the real authorizer refuses it"
    } else {
        "refused by the policy, and the real authorizer lets it through"
    };
    let from = match decided.rule {
        Rule::OnTheHolder => "decided on the control actor's holder, so under every change the client heard committed \
                              before it was sent"
            .to_owned(),
        Rule::Elsewhere => "decided off the control actor's holder, so under what a node of a run of it had heard of \
                            that log within the window on its own clock"
            .to_owned(),
    };
    Err(format!(
        "{} answered by node {} was {what} ({} by {:?}) under each of the {} states of {control}'s log it may have \
         been decided under: {from}, the states of {states:?} of the {} as served",
        decided.actor,
        decided.node,
        decided.request.action.as_str(),
        decided.request.principal,
        states.len(),
        control_log.len(),
    ))
}
