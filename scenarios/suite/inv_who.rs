//! Every committed move records who made it, for whom and why, as the kernel built them (S-AUTH-01): "from the verified
//! credential for a request, from the causing commit for a follow-on, or as the platform principal for a move the kernel
//! makes on its own", "never set or changed by request input, a header, a record field or module output". Written from
//! S-AUTH-01's words, and from the parts of S-AUTH-07 and S-AUTH-08 those words lean on: a follow-on "runs with the
//! principal and acting_for stored ... when that commit was made", "no app's follow-on ever acts as the platform", and a
//! caller is one of the closed kinds, of which a credential yields only a person, an agent acting for a person, the
//! platform for the platform's own issuer, or no one.
//!
//! It reads each node's log of each actor as that node serves it, and what the one client saw of each try at a node's
//! front: the HTTP request its caller sent and the answer it was shown (`Sees::tried`), and the asks that try's shell
//! made, each with the reply it heard (`Heard::front_try`). Every commit of every log read is judged once, at the first
//! look that reads it, by what its cause says it is:
//!
//! - (a) A request's principal is of a kind a verified credential gives, and acts for no one but whom that kind does: a
//!   person for no one else (no `acting_for`, or itself), an agent for a person other than itself, and the platform and
//!   an anonymous caller for no one. No request is of the app kind, which no credential yields.
//! - (b) A request's person is the one its caller was verified as. Each try at a node's front that asked this commit's
//!   move, under its key, of this actor shows what its shell asked to verify its caller: the tenant's log asked the
//!   standing of a person (`ReadStanding`), or the cluster's log answered the platform issuer's keys. An ask is part of
//!   that verifying only when the route that made it says it was made for the caller (`Heard::asked_for`): the same ask
//!   of a person's standing is how a route finds who a person the request names by subject is (a give's holder, or a
//!   record's `User` input), and where it falls among the try's asks never says which. The commit's person
//!   (`Principal::person`, the one a person is, or an agent acts for) is that person, in an actor of that log's tenant;
//!   or, for the platform's issuer, the commit is the platform's.
//! - (b, kept) Where no try of it shows its verifying, its node decided under an answer it kept, which decision 200
//!   allows for 10 s and no more, so that is held: its person is one a try presenting the same issuer, audience and
//!   subject was verified as, in that tenant's log, which is of the actor's tenant; and the try's node, in the same
//!   life (`FrontTry::life`), had taken that log's answer of that person's standing, found, before its shell made its
//!   first ask past verifying, its window counted from when the answer's own ask was made, no more than 10 s before
//!   that ask on the node's own monotonic clock (`made_mono` of the answer's ask against `made_mono` of the deciding
//!   ask: decision 210, that the window counts from the ask, not the answer heard), read at or past the last write or
//!   Gone of that log it took, with no refusal of that standing, and no write or Gone of that log, taken since. What
//!   came before the decision is told by the shells' own moments (`Heard::made_at`, `Sees::taken`): an answer counts
//!   only if a shell of that node took it before the deciding shell made its ask, as production keeps what a shell
//!   takes when it takes it. The decision is taken to be that first ask past verifying: production makes it in the same
//!   poll of its shell as its last kept answer (the standing, verifying's last stage), with no wait between, so no
//!   answer can be taken in between. Each such match is counted apart from those held to their own try's verifying. One
//!   with no credential, or whose subject no try's verifying has shown, is counted, not judged.
//! - (a') A request whose principal is the hook kind was made by one of its app's inbound routes and nothing else
//!   (S-AUTH-08: only an app's inbound route yields the hook kind, after its verifier holds, S-DOOR-05): its key is that
//!   route's, `hook/<route>/<event>`, the route being the principal's id, and every try matched to it was a delivery to
//!   a path under `/hooks/` of a tenant's app. A credential, a header or a body that yields it any other way breaks it.
//! - (b') What a person was told of who they are (`POST /api/authorize`, the answer's `caller`) is the id their
//!   credential's subject was verified as.
//! - (b'') Each move a try's shell asks is asked as (a) and (b) hold a request's commit, before any commit holds it and
//!   whatever its policy decides; and a credential of an issuer no try verified as the platform's never asks as the
//!   platform (S-AUTH-08: no credential id prefix, tenant name, field value or label yields the platform kind). That is
//!   held only where a try is matched to the move: a request's commit in an app's records, and a move a shell asks of
//!   one (`asked_move`), once a try has shown which issuer is the platform's. Each such request and move is counted,
//!   and that count is the one `judged` gives (S-AUTH-08's); what it judges for S-AUTH-01 and S-AUTH-07 is counted
//!   beside it, in `counted`, since it claims neither yet.
//! - (c) A follow-on in one of an app's record actors (a fire, a module's or an effect's answer, an intent, a message, a
//!   message's outcome) acts as the commit that caused it stored: the commit at the position its row names (`caused_by`,
//!   or a message's outcome's `sent_at`) in its own log, or else the commit, in any log read, whose follow-on keys hold
//!   its key. From another app's actor (no storm message reaches one yet), it acts as an app, for the person its cause
//!   acted for. None acts as the platform. One whose cause no log read so far holds waits for a later look; one still
//!   waiting at the run's end is counted, not judged.
//! - (d) A move the kernel makes on its own acts as the platform, for no one: a commit with a kernel cause, and one that
//!   holds only claims and writes no record (S-AUTH-07's bookkeeping class).
//!
//! What it doesn't judge yet, and why:
//! - the id itself, a keyed digest under the tenant's identity key, which a judge could only work out again with
//!   production's own function; and the identity record sealed under the person's key that links the id to a person;
//! - a binding's marks: without "signs people in" a credential yields only an agent, and with "manages apps" an agent may
//!   act for a person in the moves that make, change and delete an app; (b) takes a person or an agent for the person it
//!   verified, whatever its binding's marks say, and every storm binding signs people in;
//! - whether a node gave out an id past decision 200's window after the person's erasure, since the storm erases no one;
//! - a write or a Gone of a tenant's log that a node's own program heard, not a try's shell (an app's rename or delete
//!   carried as the platform, say): it reads only what a shell asked, so a node that went on deciding under an answer it
//!   kept past such an end is not seen;
//! - a decision under a kept binding (`ReadBinding`) or a kept app (`ReadApp`), which production keeps within the same
//!   window: (b, kept) holds only a person's standing;
//! - a decision under a standing its node never kept: (b, kept) counts each found standing a shell of that node took
//!   as kept, and a lookup of a person by subject for one request alone (`temper_api::Asking::for_the_request_alone`)
//!   is kept by no node, while `Heard::asked_for` names it as it names a give's lookup, which a node keeps;
//! - a request to a control actor (a deploy, a grant, a key's write) or to a platform log, held to (a) alone and counted
//!   apart, since neither is a move a shell asks (`asked_move`), so a tenant's credential acting as the platform there,
//!   where the platform kind holds its built-in permits, is not seen; an app's maker is S-TENANT-09's;
//! - that a caller's kind is carried in every policy request, so a policy can reserve an action for a person and refuse
//!   an agent acting for that person (S-AUTH-08): it reads the commits and the shells' asks, and no policy request;
//! - that a node's certificate proves only which member node is speaking and yields no caller kind (S-AUTH-08): it reads
//!   nothing of a node's certificate;
//! - a follow-on of a control actor or a platform log.
//!
//! S-AUTH-01's planted defect, an `X-Acting-For` header or a record field named `acting_for` copied into the move's
//! acting_for, is reached by callers_across.rs's header; no storm app has a field named `acting_for`.
//!
//! It names S-AUTH-08 in `covers()`, of which it holds (a) and (b''), and not the kind carried in every policy request,
//! a node's certificate, a tenant's credential acting as the platform in a control actor or a platform log, or the
//! "signs people in" mark (above). plantwriter-2's plant of that entry's defect, a credential whose subject starts
//! `service:` read as the kernel's own principal, broke it first on storm seeds 16, 35 and 54 at e60b278ae (main
//! 7c73ca3e3), but on none of the clean seeds 0 to 3 the plant runner tries, on this storm or the tenants storm, at
//! f53e94bf: no storm caller presents such a credential on those seeds. It was taken out (v2-dst-claims, 21 November),
//! and v2-dst-claims's plant (plants/S-AUTH-08/a-made-app-records-its-maker-as-the-app.patch) stands for the entry: a
//! person's request that makes an app is committed on the tenant's platform log as the app kind, which no credential
//! yields, so (a) broke first on each of the tenants storm's clean seeds 0 to 3 at f53e94bf, at setup's app make.
//! check = "tenants_and_sign_in_hold_through_a_storm"
//! invariant = "a_move_records_its_caller"
//! covers = ["S-AUTH-08"] owner = "suite-tenant-auth"
//! route = "dst"
//!
//! It names S-AUTH-01 in `covers()`, of which it holds (a): a move the kernel makes on its own is the platform's, for
//! no one, and acting_for comes only from a verified credential. v2-dst-claims's plant
//! (plants/S-AUTH-01/an-identity-record-is-made-for-its-person.patch) has a tenant's platform log record the identity
//! record the kernel makes the first time a person is verified there as the platform acting for that person; every
//! seed's setup verifies its tenants' people, so (a) broke first on each of the tenants storm's clean seeds 0 to 3 at
//! f53e94bf (`temper-v2 plant`, 21 November). The header defect above, which the storm's callers across send on few
//! seeds, missed on those seeds and was not filed.
//! check = "tenants_and_sign_in_hold_through_a_storm"
//! invariant = "a_move_records_its_caller"
//! covers = ["S-AUTH-01"] owner = "suite-tenant-auth"
//! route = "dst"
//!
//! While the run goes on a look reads, after each transition, each log a commit or a restore of it changed (decision
//! 208: `Seen::shown`, `Unread::look_at`), and at the run's end every log a node serves. A log a look can't read,
//! whatever failed, and every log of a node whose disk a fault changed where it lay, is deferred, never skipped
//! (scenarios/suite/unread.rs): read again at every later look and judged at the first that reads it; at the run's end,
//! after the quiet phase, one still unread breaks this. Known gap: a commit compaction takes from a log before any look
//! reads it is never seen.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_api::AskedFor;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::asked::AskedMove;
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, CommitCause, CommitKey, CommitRecord, Conditional, MoveRequest};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::platform::{
    CLUSTER_LOG, LogPosition, PlatformAction, PlatformRefusal, PlatformReply, PlatformRequest, field,
};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Event;

use super::front;
use super::inv_acts_in::{Shown, shown_in};
use super::invariant::{Broken, FrontTry, Heard, Invariant, Observed, Seen, Sees, Snapshot, SpecId, decoded_row};
use super::unread::Unread;

#[derive(Debug, Default)]
pub struct MovesRecordTheirCaller {
    unread: Unread,
    kept: RefCell<WhoSoFar>,
}

/// What a look carries to the next.
#[derive(Debug, Default)]
struct WhoSoFar {
    /// Each node's log of each actor, as a look last read it: each row as the node holds it, and the commit it reads as.
    logs: BTreeMap<(u64, String), WhoRows>,
    /// Each follow-on key a commit read so far stored, with the actor whose log holds that commit and its principal.
    sent: BTreeMap<CommitKey, Vec<(String, Principal)>>,
    /// Each follow-on whose cause no log read so far held, by its node, actor and position.
    waiting: BTreeSet<(u64, String, u64)>,
    /// How many of the client's finished asks have been read.
    heard_read: usize,
    /// The tries that asked a move of an actor under a caller's key, by the actor and the key, from the finished asks.
    tries_of: BTreeMap<(String, String), BTreeSet<u64>>,
    /// What each try's shell asked to verify its caller, by the try, from the finished asks.
    verifying: BTreeMap<u64, Verifying>,
    /// Each try whose shell has verified a person since the last look, to be learned from (`persons`), and each that
    /// verified the platform's issuer (`platform_issuers`).
    newly_verified: Vec<u64>,
    newly_platform: Vec<u64>,
    /// Where each try is among the tries at the nodes' fronts (`Sees::tried`), by the try, and how many are indexed.
    tries: BTreeMap<u64, usize>,
    tries_read: usize,
    /// Each person's id a try's shell verified, with the tenant's log that answered it, by the issuer, audience and
    /// subject that try's credential presents.
    persons: BTreeMap<(String, String, String), BTreeSet<(String, OpaqueId)>>,
    /// What each of a node's lives took of each tenant's log's answers that bears on deciding under a kept answer, in
    /// the order its shells took them, by the node, its life and the log; each finished ask by its id, for when its end
    /// is taken; and how many finished asks and takes have been read.
    log_answers: BTreeMap<(u64, u64, String), Vec<LogAnswer>>,
    finished: BTreeMap<u64, usize>,
    log_answers_read: usize,
    takes_read: usize,
    /// When each try's shell made its first ask past its verifying, by the try: the shells' moment, and its node's
    /// monotonic clock then, as the front last read it.
    went_on: BTreeMap<u64, (u64, Option<u64>)>,
    /// Each try that asks who its person is (`POST /api/authorize`) not judged yet, by its place among the tries.
    told: Vec<usize>,
    /// Each issuer a credential of which a try's shell verified as the platform's.
    platform_issuers: BTreeSet<String>,
    /// How many of the client's finished asks have been judged as a move's ask.
    asks_read: usize,
    counts: WhoCounts,
}

/// One node's log of one actor as a look last read it: each row as the node holds it, and the commit it reads as.
type WhoRows = Vec<((Vec<u8>, Vec<u8>), CommitRecord)>;

/// What a try's shell asked to verify its caller, as far as its finished asks show: who it verified, and whether it has
/// asked anything not for its caller since (`Heard::asked_for`), after which its verifying is over.
#[derive(Clone, Debug, Default)]
struct Verifying {
    verified: Option<Verified>,
    over: bool,
}

/// What a node's shell took of a tenant's log's answers, at the shells' moment it took it: a person's standing found,
/// read at this position of that log, with its node's monotonic clock when that end came; a refusal of that standing,
/// read at this position; or a write of that log's (Applied) or a Gone from it, which ends all the node kept of that
/// log, and before whose position no later answer is kept (decision 200, as production on main keeps answers).
#[derive(Clone, Debug, PartialEq, Eq)]
enum LogAnswer {
    Found {
        user: OpaqueId,
        read_at: Option<u64>,
        heard_mono: u64,
        taken_at: u64,
    },
    Refused {
        user: Option<OpaqueId>,
        read_at: Option<u64>,
        taken_at: u64,
    },
    Ended {
        at: u64,
        taken_at: u64,
    },
}

/// How a move was held to its caller's verifying, (b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldTo {
    /// To whom its own try's shell verified.
    Own,
    /// To an answer its try's node kept within decision 200's window.
    FromWhatItKept,
    /// Neither could be seen: no credential, or nothing of its try's.
    Unseen,
}

/// Who a try's shell verified its caller as, as its asks of the platform logs show.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verified {
    /// The tenant's log answered the standing of this person, there.
    Person { log: String, user: OpaqueId },
    /// The cluster's log answered the platform issuer's keys.
    Platform,
}

/// How much it judged, for the seed's report.
#[derive(Clone, Copy, Debug, Default)]
struct WhoCounts {
    /// Requests held to (a).
    requests: u64,
    /// Of those, held to the caller their try verified, (b), and to an answer their try's node kept within decision
    /// 200's window.
    verified: u64,
    kept: u64,
    /// Of those, in an app's records, with no try whose verification this saw, nor any of a try whose credential
    /// presented the same.
    unverified: u64,
    /// Of those, of a control actor or a platform log, held to (a) alone.
    elsewhere: u64,
    /// Persons told who they are, held to the person their credential was verified as.
    told: u64,
    /// Moves a try's shell asked, held to whom that try verified, to an answer its node kept within the window, and those
    /// whose verifying it could not see.
    asks: u64,
    asks_kept: u64,
    asks_unverified: u64,
    /// Follow-ons held to their cause, (c).
    follow_ons: u64,
    /// Moves the kernel made on its own, (d).
    kernel: u64,
    /// Requests and moves a shell asked whose tries presented a credential that (b'') held to the platform's issuers,
    /// with those known: S-AUTH-08's judgment, and the one count `judged` gives.
    platform_checked: u64,
}

impl Invariant for MovesRecordTheirCaller {
    fn name(&self) -> &'static str {
        "a_move_records_its_caller"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-AUTH-01", "S-AUTH-08"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|what| self.broken(what))
    }
    /// Only S-AUTH-08's judgment, the one ID it names in `covers()`: what the storm's `judged:` line sums, and the ledger
    /// reads for that ID's claim. What it judges for S-AUTH-01 and S-AUTH-07, which it names nothing of, is in `counted`.
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(kept) = self.kept.try_borrow() else {
            return vec![];
        };
        vec![(
            "requests and moves a shell asked whose credential was held to the platform's issuers",
            kept.counts.platform_checked,
        )]
    }
    fn counted(&self) -> Option<String> {
        let Ok(kept) = self.kept.try_borrow() else {
            return Some(format!("{}: {}", self.name(), in_use()));
        };
        let WhoCounts {
            requests,
            verified,
            kept: kept_answers,
            unverified,
            elsewhere,
            told,
            asks,
            asks_kept,
            asks_unverified,
            follow_ons,
            kernel,
            ..
        } = kept.counts;
        Some(format!(
            "for S-AUTH-01 and S-AUTH-07, which it claims neither of: {verified} request(s) held to the caller their try \
             verified and {kept_answers} to an answer their try's node kept within decision 200's window, {asks} \
             move(s) a shell asked held to whom its try verified and {asks_kept} to a kept answer within the window, \
             {told} person(s) told who they are, {follow_ons} follow-on(s) held to their cause and {kernel} move(s) the \
             kernel made on its own; of {requests} request(s) as each node serves them, {unverified} of an app's records \
             whose caller's verifying it could not see and {elsewhere} of a control actor or platform log held to their \
             kind alone; {asks_unverified} move(s) a shell asked whose verifying it could not see; {} follow-on(s) whose \
             cause no log it read held",
            kept.waiting.len()
        ))
    }
}

impl MovesRecordTheirCaller {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: the client's asks finished since the last, then each log a commit or a restore of this transition
    /// changed (`new`, decision 208), or at the run's end each log every node serves, and each kept from an earlier
    /// look, its rows past those judged before judged, then each follow-on still waiting for its cause.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut kept = self.kept.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        kept.hear(seen.heard());
        kept.learn(seen.tried());
        kept.hear_logs((seen.heard(), seen.taken()), seen.tried());
        kept.asks(seen.heard(), seen.tried())
            .map_err(|what| self.broken(what))?;
        kept.were_told(seen.tried()).map_err(|what| self.broken(what))?;
        let no_look = |_| None;
        let read = match new {
            Some(new) => self.unread.look_at(new, seen, no_look),
            None => self.unread.look(seen, no_look),
        }
        .map_err(|what| self.broken(what))?;
        let mut new = vec![];
        for (node, actor, rows) in read {
            let mut log = kept.logs.remove(&(node, actor.clone())).unwrap_or_default();
            let same = log
                .iter()
                .zip(rows.iter())
                .take_while(|((row, _), now)| row == *now)
                .count();
            log.truncate(same);
            for row in rows.iter().skip(same) {
                let commit = decoded_row(node, &actor, &row.1).map_err(|what| self.broken(what))?;
                for key in &commit.follow_on_keys {
                    let senders = kept.sent.entry(key.clone()).or_default();
                    if !senders.iter().any(|(by, who)| *by == actor && *who == commit.principal) {
                        senders.push((actor.clone(), commit.principal.clone()));
                    }
                }
                new.push((node, actor.clone(), commit.position));
                log.push((row.clone(), commit));
            }
            kept.logs.insert((node, actor), log);
        }
        let asking = (seen.asking(), seen.tried());
        for (node, actor, position) in new {
            self.judge(&mut kept, asking, (node, &actor, position))?;
        }
        for (node, actor, position) in std::mem::take(&mut kept.waiting) {
            self.judge_follow_on(&mut kept, (node, &actor, position))?;
        }
        Ok(())
    }

    /// One commit, at its first look, by what its cause says it is.
    fn judge(
        &self,
        kept: &mut WhoSoFar,
        asking: (&[Heard], &[FrontTry]),
        (node, actor, position): (u64, &str, u64),
    ) -> Result<(), Broken> {
        let Some(commit) = kept.commit(node, actor, position).cloned() else {
            return Ok(());
        };
        let at = |what: String| self.broken(format!("{actor} on node {node}: its commit at {position} {what}"));
        match commit.cause {
            CommitCause::Kernel(_) => kept.kernels_own(&commit).map_err(at),
            CommitCause::Move(_) if !commit.claims.is_empty() && commit.written.is_empty() => {
                kept.kernels_own(&commit).map_err(at)
            }
            CommitCause::Move(Cause::Request) => kept.request(asking, actor, &commit).map_err(at),
            CommitCause::Move(_) if is_an_apps_record(actor) => self.judge_follow_on(kept, (node, actor, position)),
            CommitCause::Move(_) => Ok(()),
        }
    }

    /// A follow-on, (c): judged now if its cause is read, or kept waiting for a later look.
    fn judge_follow_on(&self, kept: &mut WhoSoFar, (node, actor, position): (u64, &str, u64)) -> Result<(), Broken> {
        let Some(commit) = kept.commit(node, actor, position).cloned() else {
            // The row is gone from its node's log as read now: what took its place is judged on its own.
            return Ok(());
        };
        let at = |what: String| self.broken(format!("{actor} on node {node}: its commit at {position} {what}"));
        let principal = &commit.principal;
        if principal.kind() == CallerKind::Platform {
            return Err(at(format!(
                "is a follow-on ({:?}) of an app's record, and acts as the platform",
                commit.cause
            )));
        }
        let Some((by, stored)) = kept.cause_of(node, actor, &commit) else {
            kept.waiting.insert((node, actor.to_owned(), position));
            return Ok(());
        };
        kept.counts.follow_ons = kept.counts.follow_ons.saturating_add(1);
        if same_app(&by, actor) {
            if *principal != stored {
                return Err(at(format!(
                    "is a follow-on ({:?}) acting as {principal:?}, where the commit of {by} that caused it stored \
                     {stored:?}",
                    commit.cause
                )));
            }
            return Ok(());
        }
        if principal.kind() != CallerKind::App || principal.acting_for() != stored.person() {
            return Err(at(format!(
                "is a message from another app's {by}, acting as {principal:?}, not as an app for the person its cause \
                 acted for ({:?})",
                stored.person()
            )));
        }
        Ok(())
    }
}

impl WhoSoFar {
    /// This node's log of this actor's commit at this position, as last read.
    fn commit(&self, node: u64, actor: &str, position: u64) -> Option<&CommitRecord> {
        let log = self.logs.get(&(node, actor.to_owned()))?;
        log.iter()
            .map(|(_, commit)| commit)
            .find(|commit| commit.position == position)
    }

    /// The actor and the principal of the commit that caused this follow-on, if a log read so far holds it: the one at
    /// the position its row names in its own log, or one whose follow-on keys hold its key.
    fn cause_of(&self, node: u64, actor: &str, commit: &CommitRecord) -> Option<(String, Principal)> {
        let named = commit
            .caused_by
            .or_else(|| commit.message_outcome.as_ref().map(|outcome| outcome.sent_at));
        if let Some(at) = named {
            return self
                .commit(node, actor, at)
                .map(|cause| (actor.to_owned(), cause.principal.clone()));
        }
        self.sent.get(&commit.key)?.first().cloned()
    }

    /// (d): a move the kernel made on its own acts as the platform, for no one.
    fn kernels_own(&mut self, commit: &CommitRecord) -> Result<(), String> {
        self.counts.kernel = self.counts.kernel.saturating_add(1);
        let principal = &commit.principal;
        if principal.kind() != CallerKind::Platform || principal.acting_for().is_some() {
            return Err(format!(
                "is the kernel's own ({:?}), and acts as {principal:?}, not as the platform for no one",
                commit.cause
            ));
        }
        Ok(())
    }

    /// (a) and (b), for a request's commit in this actor's log.
    fn request(
        &mut self,
        (asking, tried): (&[Heard], &[FrontTry]),
        actor: &str,
        commit: &CommitRecord,
    ) -> Result<(), String> {
        self.counts.requests = self.counts.requests.saturating_add(1);
        let principal = &commit.principal;
        a_callers_kind(principal).map_err(|what| format!("is a request whose principal {what}"))?;
        let CommitKey::Caller(key) = &commit.key else {
            return Err(format!("is a request under no caller's key: {:?}", commit.key));
        };
        let mut tries = self
            .tries_of
            .get(&(actor.to_owned(), key.clone()))
            .cloned()
            .unwrap_or_default();
        tries.extend(
            asking
                .iter()
                .filter(|heard| heard.actor == actor && asked_key(&heard.body).as_deref() == Some(key.as_str()))
                .filter_map(|heard| heard.front_try),
        );
        if principal.kind() == CallerKind::Hook {
            self.through_hook_verification(tried, &tries, key, principal)
                .map_err(|what| format!("is a request under {key}, {what}"))?;
        }
        let (held, checked) = self
            .as_verified((asking, tried), &tries, (actor, principal))
            .map_err(|what| format!("is a request under {key}, {what}"))?;
        if checked {
            self.counts.platform_checked = self.counts.platform_checked.saturating_add(1);
        }
        if held == HeldTo::Own {
            self.counts.verified = self.counts.verified.saturating_add(1);
        } else if held == HeldTo::FromWhatItKept {
            self.counts.kept = self.counts.kept.saturating_add(1);
        } else if is_an_apps_record(actor) {
            self.counts.unverified = self.counts.unverified.saturating_add(1);
        } else {
            // A request of a control actor or a platform log is no move a shell asks (`asked_move`), so no try is matched
            // to it: it is held to (a) alone.
            self.counts.elsewhere = self.counts.elsewhere.saturating_add(1);
        }
        Ok(())
    }

    /// (a'): a hook principal's move is its route's, under the route's key, from deliveries to a hooks path alone.
    fn through_hook_verification(
        &self,
        tried: &[FrontTry],
        tries: &BTreeSet<u64>,
        key: &str,
        principal: &Principal,
    ) -> Result<(), String> {
        let route = format!("hook/{}/", principal.id().as_str());
        if !key.starts_with(&route) {
            return Err(format!(
                "acts as the route {principal:?} under a key that is no route's ({route}...)"
            ));
        }
        for one in tries.iter().filter_map(|one| tried.get(*self.tries.get(one)?)) {
            let path = one.request.path.split('?').next().unwrap_or_default();
            let at_a_route = path.starts_with("/tenants/") && path.split('/').nth(5) == Some("hooks");
            if one.request.method != "POST" || !at_a_route {
                return Err(format!(
                    "acts as the route {principal:?}, and its try was {} {path}, no delivery to a route",
                    one.request.method
                ));
            }
        }
        Ok(())
    }

    /// (b): whether this principal, of a move asked of this actor by these tries, is held to whom they verified: each
    /// try's own verifying, or, where none of them shows any, as a node that answered from what it kept shows none
    /// (decision 200), whom a try presenting the same issuer, audience and subject was verified as. `HeldTo::Unseen` if
    /// neither is known. And a credential of an issuer that no try verified as the platform's never acts as the platform
    /// (b''): beside how it was held, whether these tries presented a credential that this held to the platform's issuers,
    /// with those known, which is S-AUTH-08's judgment.
    fn as_verified(
        &self,
        (asking, tried): (&[Heard], &[FrontTry]),
        tries: &BTreeSet<u64>,
        (actor, principal): (&str, &Principal),
    ) -> Result<(HeldTo, bool), String> {
        let shown: Vec<Shown> = tries
            .iter()
            .filter_map(|one| tried.get(*self.tries.get(one)?))
            .filter_map(|one| shown_in(&one.request))
            .collect();
        let checked = !shown.is_empty() && !self.platform_issuers.is_empty();
        if principal.kind() == CallerKind::Platform
            && checked
            && let Some(other) = shown.iter().find(|one| !self.platform_issuers.contains(&one.issuer))
        {
            return Err(format!(
                "its credential is {}'s, which is no issuer of the platform's, and it acts as the platform",
                other.issuer
            ));
        }
        let verified: Vec<&Verified> = tries
            .iter()
            .filter_map(|one| self.verifying.get(one)?.verified.as_ref())
            .collect();
        if verified.is_empty() {
            return self
                .as_kept((asking, tried), tries, (actor, principal))
                .map(|held| (held, checked));
        }
        for one in verified {
            match one {
                Verified::Platform if principal.kind() != CallerKind::Platform => {
                    return Err(format!(
                        "whose try verified the platform's issuer, acts as {principal:?}"
                    ));
                }
                Verified::Person { log, user } if principal.person() != Some(user) => {
                    return Err(format!(
                        "whose try {log} verified as person {}, acts as {principal:?}",
                        user.as_str()
                    ));
                }
                Verified::Person { log, .. }
                    if !matches!(principal.kind(), CallerKind::Person | CallerKind::AgentForPerson) =>
                {
                    return Err(format!(
                        "whose try {log} verified a person, acts as {principal:?}, which is no person nor an agent for one"
                    ));
                }
                Verified::Person { log, .. } if tenant_of(log).is_none() || tenant_of(log) != tenant_of(actor) => {
                    return Err(format!(
                        "whose try was verified in {log}, which is not its actor's tenant's, acts in {actor}"
                    ));
                }
                Verified::Platform | Verified::Person { .. } => {}
            }
        }
        Ok((HeldTo::Own, checked))
    }

    /// (b) for a move none of whose tries shows its verifying, as a node that answered from what it kept shows none
    /// (decision 200). Each such try that presents a credential is held to it: the person the move acts as, or for, is
    /// one its credential's subject was verified as, and the try's node, in the same life, heard that tenant's log answer
    /// that person's standing at most `KEPT_FOR_MS` before the try went on past its verifying, read at or past the last
    /// write or Gone of that log the node heard, with no write, Gone or refusal of that standing heard since. A try with
    /// no credential, or whose subject no try's verifying has shown, is `Unseen`.
    fn as_kept(
        &self,
        (asking, tried): (&[Heard], &[FrontTry]),
        tries: &BTreeSet<u64>,
        (actor, principal): (&str, &Principal),
    ) -> Result<HeldTo, String> {
        let mut held = HeldTo::Unseen;
        for at in tries {
            let Some(one) = self.tries.get(at).and_then(|place| tried.get(*place)) else {
                continue;
            };
            let Some(shown) = shown_in(&one.request) else {
                continue;
            };
            let subject = (shown.issuer.clone(), shown.audience.clone(), shown.subject.clone());
            let Some(ids) = self.persons.get(&subject) else {
                continue;
            };
            let Some((log, user)) = principal
                .person()
                .and_then(|person| ids.iter().find(|(_, id)| id == person))
            else {
                return Err(format!(
                    "whose credential's subject {} was verified as {ids:?}, acts as {principal:?}",
                    shown.subject
                ));
            };
            if tenant_of(log).is_none() || tenant_of(log) != tenant_of(actor) {
                return Err(format!(
                    "whose credential's subject {} was verified in {log}, which is not its actor's tenant's, acts in \
                     {actor}",
                    shown.subject
                ));
            }
            let went_on = self.went_on.get(at).copied().or_else(|| {
                asking
                    .iter()
                    .filter(|heard| heard.front_try == Some(*at) && verifying_ask(heard).is_none())
                    .map(|heard| (heard.made_at, heard.made_mono))
                    .min_by_key(|(made_at, _)| *made_at)
            });
            let Some(went_on) = went_on else {
                continue;
            };
            let Some(life) = one.life else {
                return Err(format!(
                    "whose try {at} showed no verifying, at node {} whose life the front could not tell",
                    one.node
                ));
            };
            self.within_the_window((one.node, life, log), user, went_on)
                .map_err(|why| {
                    format!(
                        "whose try {at} at node {}'s front showed no verifying, acts as person {} under {log}'s answer of \
                         that person's standing, which {why}",
                        one.node,
                        user.as_str()
                    )
                })?;
            held = HeldTo::FromWhatItKept;
        }
        Ok(held)
    }

    /// Whether this node, in this life, could decide when its shell made its first ask past verifying (the shells'
    /// moment, and its monotonic clock then) under an answer of this tenant's log of this person's standing that it
    /// kept, as production on main keeps one: the last such answer its shells took before that moment, found, read at or
    /// past the last write or Gone of that log they took, and no more than `KEPT_FOR_MS` before on the node's monotonic
    /// clock, with no refusal of that standing, nor any write or Gone of that log, taken since.
    fn within_the_window(
        &self,
        (node, life, log): (u64, u64, &str),
        user: &OpaqueId,
        (decided_at, decided_mono): (u64, Option<u64>),
    ) -> Result<(), String> {
        let answers = self
            .log_answers
            .get(&(node, life, log.to_owned()))
            .map_or(&[][..], Vec::as_slice);
        let (mut ended_at, mut kept) = (0_u64, None);
        for answer in answers {
            let (LogAnswer::Found { taken_at, .. }
            | LogAnswer::Refused { taken_at, .. }
            | LogAnswer::Ended { taken_at, .. }) = answer;
            if *taken_at > decided_at {
                break;
            }
            match answer {
                LogAnswer::Found {
                    user: found,
                    read_at,
                    heard_mono,
                    ..
                } => {
                    // As production keeps one: a found standing read at or past the last end it took is kept from now, and
                    // one read before it, or at no position of the log, ends what it kept of that standing.
                    if found == user {
                        kept = read_at.filter(|at| *at >= ended_at).map(|_| *heard_mono);
                    }
                }
                LogAnswer::Refused {
                    user: refused, read_at, ..
                } => {
                    ended_at = ended_at.max(read_at.unwrap_or_default());
                    if refused.as_ref() == Some(user) {
                        kept = None;
                    }
                }
                LogAnswer::Ended { at, .. } => {
                    ended_at = ended_at.max(*at);
                    kept = None;
                }
            }
        }
        let Some(heard_mono) = kept else {
            return Err(
                "its node, in that life, had not taken it found before it decided, or had taken a refusal of it, or a \
                 write or Gone of that log, since"
                    .to_owned(),
            );
        };
        let Some(decided_mono) = decided_mono else {
            return Err("its node's monotonic clock could not be read when it decided".to_owned());
        };
        let age = decided_mono.saturating_sub(heard_mono);
        if age > KEPT_FOR_MS {
            return Err(format!(
                "its node heard it {age} ms before on its own monotonic clock, past decision 200's {KEPT_FOR_MS} ms"
            ));
        }
        Ok(())
    }

    /// Each finished ask indexed by its id, and each end a shell took since the last look read for what its node, in
    /// that try's life, took of a tenant's log's answers (`LogAnswer`), in the order taken: production keeps what a
    /// shell takes, when it takes it.
    fn hear_logs(&mut self, (heard, taken): (&[Heard], &[(u64, u64)]), tried: &[FrontTry]) {
        for (at, one) in heard.iter().enumerate().skip(self.log_answers_read) {
            self.finished.insert(one.id, at);
        }
        self.log_answers_read = heard.len();
        for (id, taken_at) in taken.get(self.takes_read..).unwrap_or_default() {
            let Some(one) = self.finished.get(id).and_then(|at| heard.get(*at)) else {
                // An end its shell took before the judge heard it finished, which can't come, or of an ask not sent.
                self.takes_read = self.takes_read.saturating_add(1);
                continue;
            };
            let the_try = one
                .front_try
                .and_then(|try_of| self.tries.get(&try_of))
                .and_then(|place| tried.get(*place));
            let Some(the_try) = the_try else {
                return;
            };
            self.takes_read = self.takes_read.saturating_add(1);
            let (Some(life), Some(answer), Ok(RunningScope::PlatformLog(_))) =
                (the_try.life, log_answer(one, *taken_at), mint_running(&one.actor))
            else {
                continue;
            };
            self.log_answers
                .entry((the_try.node, life, one.actor.clone()))
                .or_default()
                .push(answer);
        }
    }

    /// (a) and (b) for each move a try's shell asked, finished since the last look: the principal it asks as is whom
    /// its try verified, before any commit holds it, whatever the policy decides of it.
    fn asks(&mut self, heard: &[Heard], tried: &[FrontTry]) -> Result<(), String> {
        let from = self.asks_read;
        for one in heard.get(from..).unwrap_or_default() {
            let Some(at) = one.front_try else {
                continue;
            };
            for asked in asked_moves(&one.body) {
                if asked.key.is_empty() {
                    continue;
                }
                let said = |what: String| {
                    format!(
                        "try {at}'s shell asked {} of {} as {what}",
                        asked.action.as_str(),
                        one.actor
                    )
                };
                a_callers_kind(&asked.principal).map_err(|what| said(format!("a principal {what}")))?;
                let tries = BTreeSet::from([at]);
                let (held, checked) = self
                    .as_verified((&[], tried), &tries, (&one.actor, &asked.principal))
                    .map_err(|what| said(format!("one {what}")))?;
                if checked {
                    self.counts.platform_checked = self.counts.platform_checked.saturating_add(1);
                }
                match held {
                    HeldTo::Own => self.counts.asks = self.counts.asks.saturating_add(1),
                    HeldTo::FromWhatItKept => self.counts.asks_kept = self.counts.asks_kept.saturating_add(1),
                    HeldTo::Unseen => self.counts.asks_unverified = self.counts.asks_unverified.saturating_add(1),
                }
            }
        }
        self.asks_read = heard.len();
        Ok(())
    }

    /// Each of the client's asks finished since the last look: which try asked which move of which actor, and what each
    /// try's shell asked to verify its caller. A shell asks one ask at a time, so a try's asks end in the order it made
    /// them: those it made for its caller (`Heard::asked_for`) first, the last standing among them being whom it
    /// verified (one asked again at a later count of erasures replaces the one before), until it asks anything not for
    /// its caller. Which asks are for its caller is the route's word, never their order: where its node decided its
    /// caller under an answer it kept, the try's first ask of a person's standing may be a lookup of another person the
    /// request names by subject.
    fn hear(&mut self, heard: &[Heard]) {
        for one in heard.get(self.heard_read..).unwrap_or_default() {
            let Some(at) = one.front_try else { continue };
            if let Some(key) = asked_key(&one.body) {
                self.tries_of.entry((one.actor.clone(), key)).or_default().insert(at);
            }
            if verifying_ask(one).is_none() && !self.went_on.contains_key(&at) {
                self.went_on.insert(at, (one.made_at, one.made_mono));
            }
            let verifying = self.verifying.entry(at).or_default();
            if verifying.over {
                continue;
            }
            match verifying_ask(one) {
                Some(Some(verified)) => {
                    verifying.over = verified == Verified::Platform;
                    if verified == Verified::Platform {
                        self.newly_platform.push(at);
                    } else {
                        self.newly_verified.push(at);
                    }
                    verifying.verified = Some(verified);
                }
                Some(None) => {}
                None => verifying.over = true,
            }
        }
        self.heard_read = heard.len();
    }

    /// Each try at the nodes' fronts begun since the last look, indexed; and each person a try's shell verified since,
    /// kept by what that try's credential presents. Its verifying may end before the try is indexed, in the same
    /// transition, so one not indexed yet is learned from at a later look.
    fn learn(&mut self, tried: &[FrontTry]) {
        for (at, one) in tried.iter().enumerate().skip(self.tries_read) {
            self.tries.insert(one.try_of, at);
            if one.request.method == "POST" && one.request.path == "/api/authorize" {
                self.told.push(at);
            }
        }
        self.tries_read = tried.len();
        let mut later = vec![];
        for at in std::mem::take(&mut self.newly_platform) {
            match self.tries.get(&at).and_then(|place| tried.get(*place)) {
                Some(one) => {
                    if let Some(shown) = shown_in(&one.request) {
                        self.platform_issuers.insert(shown.issuer);
                    }
                }
                None => later.push(at),
            }
        }
        self.newly_platform = later;
        let mut later = vec![];
        for at in std::mem::take(&mut self.newly_verified) {
            let Some(one) = self.tries.get(&at).and_then(|place| tried.get(*place)) else {
                later.push(at);
                continue;
            };
            let (
                Some(shown),
                Some(Verifying {
                    verified: Some(Verified::Person { log, user }),
                    over: true,
                }),
            ) = (shown_in(&one.request), self.verifying.get(&at))
            else {
                // Its verifying goes on: the last standing it asks is whom it verified.
                if self.verifying.get(&at).is_some_and(|verifying| !verifying.over) {
                    later.push(at);
                }
                continue;
            };
            let subject = (shown.issuer, shown.audience, shown.subject);
            self.persons
                .entry(subject)
                .or_default()
                .insert((log.clone(), user.clone()));
        }
        self.newly_verified = later;
    }

    /// Each person told who they are (`POST /api/authorize`, done) is the person their credential was verified as: what
    /// the front showed them names the id its verifying of that credential's subject found. A person's credential only;
    /// an agent is told its own id. One whose subject no try's verifying has shown yet waits for a later look.
    fn were_told(&mut self, tried: &[FrontTry]) -> Result<(), String> {
        let mut later = vec![];
        for at in std::mem::take(&mut self.told) {
            let Some(one) = tried.get(at) else { continue };
            let Some(answer) = one.answer.as_ref() else {
                if one.ended_ms.is_none() {
                    later.push(at);
                }
                continue;
            };
            let Some(shown) = shown_in(&one.request).filter(|shown| shown.program.is_none() && answer.status == 200)
            else {
                continue;
            };
            let Some(ids) = self
                .persons
                .get(&(shown.issuer.clone(), shown.audience.clone(), shown.subject.clone()))
            else {
                later.push(at);
                continue;
            };
            let caller = front::said(answer, "caller");
            if !caller
                .as_deref()
                .is_some_and(|caller| ids.iter().any(|(_, id)| id.as_str() == caller))
            {
                return Err(format!(
                    "try {} at node {}'s front told {} they are {caller:?}, where their credential was verified as \
                     {ids:?}",
                    one.try_of, one.node, shown.subject
                ));
            }
            self.counts.told = self.counts.told.saturating_add(1);
        }
        self.told = later;
        Ok(())
    }
}

/// What this finished ask of a try's shell says of its caller's verifying: `None` if it is no verifying ask, which is
/// any its shell did not make for its caller (`Heard::asked_for`), a lookup of a person by subject among them; `Some` of
/// whom it verified if it found that: a person's standing in a tenant's log, or the platform issuer's keys in the
/// cluster's log; and `Some(None)` for a verifying ask that says neither, such as whose a pair is or the binding.
fn verifying_ask(heard: &Heard) -> Option<Option<Verified>> {
    if heard.asked_for != AskedFor::TheCaller {
        return None;
    }
    let asked = PlatformRequest::from_bytes(&heard.body).ok()?;
    let found = match &heard.ended {
        Some(Event::Answered { reply, .. }) => match PlatformReply::from_bytes(reply) {
            Ok(PlatformReply::Found { fact, .. }) => Some(fact),
            _ => None,
        },
        _ => None,
    };
    match asked.action {
        PlatformAction::ReadStanding if heard.actor != CLUSTER_LOG => {
            let user = asked.input.iter().find_map(|(name, value)| match value {
                Value::User(user) if name == field::USER => Some(user.clone()),
                _ => None,
            });
            Some(found.and(user).map(|user| Verified::Person {
                log: heard.actor.clone(),
                user,
            }))
        }
        PlatformAction::ResolveIssuer if heard.actor == CLUSTER_LOG => Some(
            found
                .filter(|fact| fact.keys().any(|name| name.as_str() == field::KEYS))
                .map(|_| Verified::Platform),
        ),
        PlatformAction::ReadBinding => Some(None),
        _ => None,
    }
}

/// The caller's key of the move this body asks, in whichever form a shell asks one, if it asks one.
fn asked_key(body: &[u8]) -> Option<String> {
    asked_moves(body)
        .into_iter()
        .map(|asked| asked.key)
        .find(|key| !key.is_empty())
}

/// The moves this body asks, in whichever form a shell asks them: one, or each of an ask about moves.
fn asked_moves(body: &[u8]) -> Vec<MoveRequest> {
    if let Ok(asked) = MoveRequest::from_bytes(body) {
        return vec![asked];
    }
    if let Ok(asked) = Conditional::from_bytes(body) {
        return vec![asked.request];
    }
    if let Ok(asked) = GrantedMove::from_bytes(body) {
        return vec![asked.request];
    }
    if let Ok(asked) = AskedMove::from_bytes(body) {
        return asked.requests;
    }
    AskedOfASet::from_bytes(body)
        .ok()
        .map(|asked| asked_moves(&asked.asked))
        .unwrap_or_default()
}

/// Whether this actor is one of an app's records, not its control actor nor a platform log.
fn is_an_apps_record(actor: &str) -> bool {
    matches!(mint_running(actor), Ok(RunningScope::Actor(handle)) if handle.scope().actor().as_str() != CONTROL_ACTOR)
}

/// Whether these two actors are of one app.
fn same_app(one: &str, other: &str) -> bool {
    let its_app = |actor: &str| match mint_running(actor) {
        Ok(RunningScope::Actor(handle)) => Some(handle.app().app_key_prefix()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => None,
    };
    its_app(one).is_some() && its_app(one) == its_app(other)
}

/// The tenant this actor, or this platform log, is held under, by the bits of its id.
fn tenant_of(actor: &str) -> Option<u128> {
    let handle = match mint_running(actor).ok()? {
        RunningScope::Actor(handle) => handle.app().tenant(),
        RunningScope::PlatformLog(handle) => handle,
    };
    Some(handle.scope().tenant().bits())
}

/// (a): a principal is of a kind a verified credential gives, acting for no one but whom that kind does: a person for no
/// one else, an agent for a person other than itself, the platform and an anonymous caller for no one; none is the app.
fn a_callers_kind(principal: &Principal) -> Result<(), String> {
    let (acting_for, id) = (principal.acting_for(), principal.id());
    let fits = match principal.kind() {
        CallerKind::Person => acting_for.is_none_or(|person| person == id),
        CallerKind::AgentForPerson => acting_for.is_some_and(|person| person != id),
        CallerKind::Platform | CallerKind::Anonymous | CallerKind::Hook => acting_for.is_none(),
        CallerKind::App => false,
    };
    if fits {
        Ok(())
    } else {
        Err(format!("{principal:?} is no caller a verified credential gives"))
    }
}

/// Decision 200's window, in SPEC's words (S-AUTH-01, S-TENANT-09): a node may decide under what it last heard of a
/// tenant's platform log for at most 10 s since it last heard that log's answer.
const KEPT_FOR_MS: u64 = 10_000;

/// What this finished ask of a platform log, whose end its shell took at this moment, took of the log's answer that
/// bears on deciding under a kept answer: a person's standing found or refused, or a write of that log's or a Gone from
/// it. A found standing whose end came with no clock read is no answer production keeps.
fn log_answer(heard: &Heard, taken_at: u64) -> Option<LogAnswer> {
    let Some(Event::Answered { reply, .. }) = &heard.ended else {
        return None;
    };
    // An ask made with no clock read is one the node's shell keeps nothing of the answer of, and clears nothing by: its
    // window counts from when it was made.
    let heard_mono = heard.made_mono?;
    let asked = PlatformRequest::from_bytes(&heard.body).ok()?;
    let at_this = |read: &[LogPosition]| read.iter().find(|one| one.log == heard.actor).map(|one| one.position);
    let user = asked.input.iter().find_map(|(name, value)| match value {
        Value::User(user) if name == field::USER => Some(user.clone()),
        _ => None,
    });
    let standing = asked.action == PlatformAction::ReadStanding;
    let fact = matches!(
        asked.action,
        PlatformAction::ReadBinding | PlatformAction::ReadStanding | PlatformAction::ReadApp
    );
    let user_of_a_standing = || user.clone().filter(|_| standing);
    match PlatformReply::from_bytes(reply) {
        Ok(PlatformReply::Applied { position, .. }) => Some(LogAnswer::Ended { at: position, taken_at }),
        Ok(PlatformReply::Refused {
            reason: PlatformRefusal::Gone,
            read,
        }) => Some(LogAnswer::Ended {
            at: at_this(&read).unwrap_or(u64::MAX),
            taken_at,
        }),
        Ok(PlatformReply::Refused { read, .. }) if fact => Some(LogAnswer::Refused {
            user: user_of_a_standing(),
            read_at: at_this(&read),
            taken_at,
        }),
        Ok(PlatformReply::Found { read, .. }) if standing => Some(LogAnswer::Found {
            user: user?,
            read_at: at_this(&read),
            heard_mono,
            taken_at,
        }),
        Err(_) if standing => Some(LogAnswer::Refused {
            user: user_of_a_standing(),
            read_at: None,
            taken_at,
        }),
        Ok(PlatformReply::Found { .. } | PlatformReply::Refused { .. }) | Err(_) => None,
    }
}

/// What a borrow of this check's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
