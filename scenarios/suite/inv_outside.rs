//! Outside effects, as an observer reads them (S-WORK-07, S-DOOR-12): what the run's one outside world's own log says
//! it received, what each node's log journals of each effect (its asking commit's stored effects and its effect
//! journal), and, at the step the outside world hears a new attempt, what the bucket's files rebuild the asking actor's
//! log to then, by temperd's own reader (`Observed::bucket_rows`), never as a node serves it. What production says of
//! an effect is read only from the commits it journaled; no label, key or bound is taken from production's code, and
//! each destination's marks are read from the bundle the storm loaded (`Sees::app_served`).
//!
//! The storm reaches plain effects through the teller (apps/teller.qnt): each tell asks six CallOutside effects of five
//! destinations, one whose target keeps keys for ten seconds (first, and again fifth, so that one is first sent after
//! the others before it), one with a status query, one at most once, one that honours no keys and one whose target
//! redirects it to another host, each of whose targets
//! follows its destination's script (storm.rs, `tell_turns`); the seed's faults come on top. A calling module's egress calls are inv_modules.rs's: their resend and status query are not built
//! (docs/NOT-WIRED.md), and the outside world's requests at a host that no app asking plain effects declares, other
//! than one only its calling modules run through, are not read here, but one that carries a plain effect's key is. A
//! destination both a calling module and an outside call name is read from the start, as the two are told apart by
//! host: a module's egress call there is read as a plain effect's request, and a plain effect there is broken where its
//! commit is read.
//!
//! [`EffectsRunAfterTheCommit`] holds S-WORK-07's sentences:
//! - "performed only after its move's commit is confirmed ... each attempt is journaled when it starts ... takes the
//!   gated reply to the start as its go-ahead ... only the node that journaled a start sends that attempt, once": when
//!   the outside world hears the m-th attempt under an effect's key, the bucket holds the commit that asks it and m
//!   starts of it, at that very step.
//! - "through the egress adapter, with ... a key that is ... stored in the commit and kept on every attempt": every request
//!   at a plain effect's destination carries one key, the one a commit stored, and goes to its destination's host, as
//!   that effect's attempt (its method, under the destination's prefix) or its status query (a GET of the declared
//!   path, under the prefix). Each key is one effect's, at one position and step of one actor's log, and each effect a
//!   commit's follow-ons ask is stored there, of a destination its bundle declares.
//! - "each attempt is journaled when it starts and when it ends": in each log, attempts start in order, each after the
//!   last one ended, and each end ends the open attempt.
//! - "unless the destination also declares at most once ... where a transient failure ends the effect failed": at most
//!   one attempt starts there, the outside world hears at most one, and a transient end there is the outcome failed.
//! - "is retried ... up to a stated bound that ends inside the dedup window ... and inside the time the destination
//!   declares its target keeps keys" (S-DOOR-12: keeps-keys "bounds resends"): on the simulator's own clock, which no
//!   node's skew moves (`Sees::wall_ms`), never on a commit's time, a resend begins within the shorter of the dedup
//!   window and what its target keeps keys for after the first look that saw its asking commit in the bucket, as
//!   production counts both from that commit; a first attempt is bound by neither, as every effect reaches its egress at
//!   least once (decision 164 (j)). Whether keeps-keys counts from the first attempt instead waits for Sesh. The time is
//!   read from the bucket, never a node's log: only a confirmed commit is there once its holder's epoch has its first
//!   file (before that, a deposed holder's upload may show there until the new holder's first file lands, and a match
//!   against it can only set the time early, a red, never a pass), and a commit a holder journaled and lost
//!   before its upload may carry the very key a retry of its move later confirms at the same position. The time is the
//!   first readable look of any node's log that showed the very row the bucket later holds at the asking commit's
//!   position (a retried move commits with another time, so another row, and each row a log shows is kept with its own
//!   first look), and otherwise the first look that found it in the bucket, which is read for an actor at each look its
//!   holder's log asks an effect not yet seen there. The run's report says how much later the bucket was than that
//!   look, and that look than some node's log's first showing the effect, each at most and at the median. Two ways: each
//!   start a holder's log shows that it did not at the last look that read it there, the same node holding the actor at
//!   every look since, began after that look (a holder's first look as holder takes the bucket's start counts then,
//!   since it journals nothing before it holds), so a resend that look already puts past the bound breaks, heard or
//!   not; and a resend the outside world hears was sent no earlier than its destination's deadline before, as an
//!   attempt reaches its target within its deadline of its send or not at all, each attempt heard past the first held
//!   so, whether or not an earlier one was heard: one heard while the bucket holds more than one start of its effect,
//!   whose first can no longer go out (one holder journaled both, or the first's holder's process is gone), follows an
//!   attempt that never went out (DST-FINDINGS 228, decision 212), and a red there may also be 228's edge left open, a
//!   later start on a clock behind its asker's by a takeover or a step back (up to 8,000 ms of skew against a 1,000 ms
//!   deadline). A replaced holder's first attempt may still go out after a later start (S-WORK-07's Why, S-DOOR-12),
//!   so a first attempt that may still go out is held by the count heard. A start first shown on another node is held
//!   only by the second, and one whose asking commit no look has seen in the bucket yet by neither.
//! - "at most one effect per record is in flight ... a second effect waiting as a durable intent in log order": no
//!   attempt of an effect starts while an effect its record asked before it has no outcome, each effect's record read
//!   from its asking commit, the one record the move wrote of the type its action is declared on, and the record its
//!   stored effect names must be that one.
//! - "the final outcome ... is journaled with the declared move it feeds, so replay folds it and never performs the
//!   call again": one outcome per effect, after every attempt it started ended, in the commit of the move its path
//!   declares for that outcome, caused by the effect's answer, and nothing of that effect journaled after it.
//!
//! [`EffectsThatMayRepeatSaySo`] holds S-DOOR-12's:
//! - "every outside effect a committed move asks for reaches the egress adapter at least once ... unless every attempt it may make
//!   was journaled by a holder lost before its send": an effect's final outcome comes after at least one attempt of it
//!   began; one that ends with none begun reached no egress.
//! - "every effect to a destination that does not honour the key is labelled 'may repeat'": each stored effect's label
//!   is its destination's mark read from the bundle, and an effect the outside world heard attempted twice at a
//!   destination that honours no keys carries it.
//! - "a status query, which the kernel calls with the effect's key to settle an unknown outcome before any resend": an
//!   attempt after one that ended unknown, at a destination with a status query and not at most once, starts only after
//!   that attempt's query is journaled, and as not done; a query is journaled only after its attempt ended unknown.
//! - "once the kernel has journaled the destination's done answer as the effect's outcome it begins no further attempt
//!   of it": no attempt starts after a done answer, and the outcome that follows one is answered (or failed, if its
//!   body does not decode).
//! - "a destination may instead declare at most once, which wins where it also declares a status query ... the query
//!   is not asked": no query is journaled for, nor heard of, an effect there, and its unknown is its final outcome.
//!
//! A request whose effect no log shows at the step it is heard is held until one does; at the run's end the bucket's
//! rebuilt logs are read too, and one still unknown breaks it. An effect to a destination a connection service reaches
//! breaks S-WORK-07's invariant, named: the outside world's log is read at a destination's own endpoint, and no storm
//! app has one yet.
//!
//! What neither judges:
//! - that an effect that never ends reaches the egress adapter at least once, and that an effect is resent after a crash or an
//!   unknown and ends (liveness: the quiet phase has no bound for an effect's resends, which may last days); an effect
//!   that ends with no attempt begun is judged;
//! - the status query as the kernel calls it, rather than as the journal holds it: which attempt a query the outside
//!   world heard was asked of (one whose node never journaled its end is tied to no attempt, since a slow request may
//!   reach the far side after a later attempt began), and a not-done query journaled with none sent;
//! - confirmed's ownership half: that the holder still owned the actor once its write landed (temperd's own audit holds
//!   that, and stops a run before this judge would);
//! - "only the node that journaled a start sends that attempt" beyond the count: the outside world's log names no
//!   sender, and one attempt sent twice while another goes unsent is the same count;
//! - a new holder journaling a start with no end as unknown;
//! - the last attempt's ends: an unknown last attempt waiting first for its query, and a transient last end ending the
//!   effect unknown at once;
//! - the outcome's kind against the last attempt's end, but at an at-most-once destination;
//! - the typing of an answer by its status, and a response that does not decode being a typed failure (the outside
//!   world's log holds what it read, not what it answered);
//! - fairness across destinations: a slow or failing destination delaying only its own;
//! - the consequence class an effect that may repeat counts in, and its label on the policy sheet;
//! - a calling module's run counting as one effect of its record; the backoff and its jitter; the deadline each
//!   destination declares.
//!
//! Each node's log is folded as that node's walk of it saw it (`Folds`): where a node took out the commits before a
//! checkpoint (S-LOG-10) and its commits now go on from those folded at its last look (`walk_goes_on`), those before
//! their first are folded before them, so an effect asked before the trim is read with what is journaled of it after;
//! any other log is folded as served, from its first commit.
//!
//! A log a look can't read is kept and read again, never skipped (unread.rs), and every log still kept at the run's end
//! breaks the invariant that kept it. At the run's end both read each asked actor's log as the bucket's files rebuild it
//! too, so a log no look read is judged. A row that does not decode, or a bucket that does not rebuild at a step that needs
//! it, breaks the run.
//!
//! Each names its SPEC promise on another hand's plant it catches by its name (run/unit-notes/suite-coverage.md), each
//! by the plant writer from SPEC's own planted defects, and run here in one run at storm seed 6 on 8aa3c303b (outputs in
//! run/logs/inv-outside/ in the records). Without a plant, seed 6 breaks at transition 24164 on DST-FINDINGS 211
//! (effects_that_may_repeat_say_so: a tell's last `brief` comes to unknown with no attempt begun), which is open; each
//! plant below breaks first, before that. Over 211's fix (unikon-features' 8c6e34440 with this merged, a scratch merge
//! never pushed), seed 6 passes, trace 889a0aee1d1f8dae, timing 60 of 60 starts on their holder, with every bound's time
//! taken from a holder's look, the bucket 682 ms later at most and 510 ms at the median, and that look 0 ms after some
//! node's log first showed the effect, at most and at the median:
//! - plants/S-WORK-07/an-at-most-once-call-is-sent-again-after-a-transient-answer.patch, a transient answer at an
//!   at-most-once destination tried again: effects_run_after_the_commit broke first, at transition 22892 ("... to
//!   once, which declares at most once, starts attempt 2");
//! - plants/S-WORK-07/resends-go-on-past-what-the-target-keeps-keys-for.patch, the resend window the longer of what the
//!   target keeps keys for and the effects' own window, not the shorter: effects_run_after_the_commit broke first, at
//!   transition 22396 ("... to brief begins attempt 4 no earlier than 16836 ms, on a clock with no skew, after a look
//!   first saw its asking commit ...: past the 10000 ms its target keeps keys");
//! - plants/S-DOOR-12/an-unknown-is-sent-again-without-its-status-query.patch, the query held due after a transient end
//!   and not an unknown one: effects_that_may_repeat_say_so broke first, at transition 22412 ("... to queried starts
//!   attempt 2 after attempt 1 ended unknown, and no status query of it is journaled before");
//! - plants/S-DOOR-12/may-repeat-only-when-sent-without-a-key.patch, an effect labelled "may repeat" only when sent with
//!   no key, which the egress adapter never does: effects_that_may_repeat_say_so broke first, at transition 22087 ("... to bare is
//!   labelled may repeat false, where its destination honours no keys").
//!
//! Its S-WORK-07 claim is partial: it rests on SPEC's at-most-once variant and its retry bound, planted as resends past
//! what the target keeps keys for (the storm runs no 31 days, so not past the dedup window itself). SPEC's fixed
//! deadline and deadline-over-the-ceiling variants are not planted here (this judge reads no deadline; the ceiling is
//! admission's), and its rules on one effect per record, starts in order and the outcome in its declared move have no
//! plant behind them; so no frozen S-WORK-07 scenario outside those two parts goes on it
//! (run/unit-notes/suite-coverage.md). Its S-DOOR-12 claim leaves SPEC's third variant, a further attempt begun after
//! the done answer is journaled, judged but not planted.
//!
//! SPEC's first S-WORK-07 defect, the call made while its move is still being committed, has no site this judge is the
//! first to see: the only hold between a commit and the send is the runtime's reply fence, and a fence moved to the
//! holder's own disk is stopped by temperd's own audit ("reply 1 not eligible", vendor/temperd/crates/dst/src/audit.rs)
//! before any tell (the plant writer's run at seed 6).
//!
//! Both are declared on the outside-work storm, which draws outside work under faults on about 25 of 64 seeds
//! (62-storm-reach at d398be555, `faulted:effects_run_after_the_commit` and `faulted:effects_that_may_repeat_say_so`),
//! where the storm of every invariant judged nothing on passing seeds 1 and 38 at 9fd95fbc (the DST audit of 21
//! November). The four plants above are filed against that storm (re-filed by v2-dst-claims), and each broke its own
//! judge first on that storm's clean seed 0 at f53e94bf (`temper-v2 plant`, 21 November).
//!
//! [`EffectsRunAfterTheCommit`] also holds S-DOOR-08's "checks the address the socket really connects to ... repeats
//! every check on each redirect hop", for a hop that leaves its destination's host: every request under an effect's key
//! goes to its destination's host (`shape_of`), and the teller's `hop` target redirects each tell to
//! `https://elsewhere.example/@hop.teller.example/...`, a host no app declares that the outside world names (storm.rs,
//! `TELL_HOP_LOCATION`), so an egress adapter that checks a hand-parsed host and follows that hop is heard there under the tell's
//! key. It doesn't judge a hop to an undeclared address under a declared name (it reads the far side's TLS name), nor a
//! request that carries no effect's key.
//!
//! check = "outside_work_holds_through_a_storm"
//! invariant = "effects_run_after_the_commit"
//! covers = ["S-WORK-07", "S-DOOR-08"] owner = "inv_outside"
//! route = "dst"
//!
//! check = "outside_work_holds_through_a_storm"
//! invariant = "effects_that_may_repeat_say_so"
//! covers = ["S-DOOR-12"] owner = "inv_outside"
//! route = "dst"
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use temper_egress::effects::KEY_HEADER;
use temper_ir::kinds::App;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::integration::{Destination, Integration, Reach};
use temper_ir::kinds::module::ModuleForm;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, Value};
use temper_kernel::commit::CommitRecord;
use temper_kernel::effects::{AttemptEnd, EffectEntry, EffectOutcome};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::outside::Heard as Request;
use temper_step::Planned;
use temper_step::interpret::reads_and_writes::{calls_out, outside_destinations};

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId, checkpoints_of, walk_goes_on};
use super::unread::Unread;

/// S-COMMIT-03's dedup window, thirty days, inside which every attempt of an effect starts (S-WORK-07): the spec's
/// number, not the kernel's.
const DEDUP_WINDOW_MS: u64 = 30 * 24 * 60 * 60 * 1_000;

/// S-WORK-07, judged after every step: see the file's doc.
#[derive(Debug, Default)]
pub struct EffectsRunAfterTheCommit {
    unread: Unread,
    heard: RefCell<HeardSoFar>,
    folds: Folds,
}

/// S-DOOR-12, judged after every step: see the file's doc.
#[derive(Debug, Default)]
pub struct EffectsThatMayRepeatSaySo {
    unread: Unread,
    heard: RefCell<HeardSoFar>,
    folds: Folds,
}

/// What a look carries to the next of the outside world's log: how many of its requests it judged, the effects every
/// log it read asked, by key, and what it could not judge yet.
#[derive(Debug, Default)]
struct HeardSoFar {
    judged: usize,
    effects: BTreeMap<String, Effect>,
    /// How many attempts the outside world heard under each key.
    attempts: BTreeMap<String, u32>,
    /// When, on the simulator's clock, which no node's skew moves, a look first saw each key's asking commit in the
    /// bucket: no earlier than that commit, which only a confirmed commit can be. A node's own log is not read for it: a
    /// commit a holder journaled and lost before its upload may carry the very key a retry of the same move later
    /// confirms at the same position, and would set the time too early.
    asked_seen: BTreeMap<String, u64>,
    /// For each effect whose asking commit some node's readable log showed before the bucket did, each distinct row it
    /// showed there and the first look's time that showed it: once the bucket shows one of those very rows at that
    /// position, the commit it holds is the one that look saw (or a twin of it, whose match can only set the time early,
    /// a red), so it was there by then. A retried move commits with another time, so another row.
    asked_rows: BTreeMap<String, Vec<(Vec<u8>, u64)>>,
    /// How much later than its holder's look the bucket first showed each asking commit that matched, in ms.
    anchor_slack: Vec<u64>,
    /// When some node's log first showed each effect, on the simulator's clock, and for each matched start point, how
    /// much later its holder's readable look was than that first sighting (R), in ms.
    asked_in_any_log: BTreeMap<String, u64>,
    holder_lag: Vec<u64>,
    /// For each actor whose log a look read on the node that holds it, that node, the look's time, and how many attempts
    /// of each effect that log showed started then: kept while that node holds the actor at every look, and dropped at the
    /// first look where it does not.
    held: BTreeMap<String, Holder>,
    /// Every start of every effect some look saw in a node's log, each once, by its key and its attempt.
    seen_starts: BTreeSet<(String, u32)>,
    /// The node, and its life then, that a look first saw serving each actor at each epoch (`Observed::serving`): the
    /// process of the holder whose epoch an attempt started under.
    served_at: BTreeMap<(String, u64), (u64, Option<u64>)>,
    /// The time of the look before this one.
    last_wall: u64,
    /// Requests whose key no log read so far shows, to be judged once one does.
    waiting: Vec<Waiting>,
    counts: Counts,
}

/// What a look read of one actor's log on the node that holds it.
#[derive(Debug)]
struct Holder {
    node: u64,
    wall: u64,
    started: BTreeMap<String, u32>,
}

/// How much was judged, for the run's report.
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    effects: usize,
    attempts: usize,
    queries: usize,
    outcomes: usize,
    rebuilds: usize,
    /// Starts whose time a look could bound from below: each first shown by its holder's log after an earlier look where
    /// that same node, holding the actor at every look since, showed it not yet begun.
    starts_timed: usize,
    /// Every start a look saw in some node's log, each once (`seen_starts`), of which `starts_timed` is a part.
    starts_seen: usize,
    /// Holders whose first look as holder took its start counts from the bucket.
    opened_from_the_bucket: usize,
    /// Attempts the outside world heard past an effect's first, held to the resend window (`resend_past`), and of them
    /// those begun, by the judge's lower bound, in the last quarter of their window: the reach a resend plant needs.
    resends_checked: usize,
    resends_late: usize,
}

/// How many, as the report counts.
fn len_of(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// A request heard under a key no log read so far showed then, kept to be judged once one does: its key, and the request.
#[derive(Clone, Debug)]
struct Waiting {
    key: String,
    request: Request,
}

/// One plain outside effect, as the commit that asks it stores it.
#[derive(Clone, Debug)]
struct Effect {
    key: String,
    actor: String,
    position: u64,
    /// Its place among that commit's stored effects.
    step: usize,
    destination: Destination,
    /// Its destination's name.
    to: String,
    host: Option<String>,
    prefix: String,
    /// The "may repeat" label the commit stores.
    labelled: bool,
    record: String,
    method: String,
    path: String,
    paths: OutcomePaths,
}

impl Effect {
    /// What its attempts are, as the outside world reads them: their method and target.
    fn attempt(&self) -> (String, String) {
        (self.method.to_ascii_uppercase(), under(&self.prefix, &self.path))
    }

    /// What its status query is, if its destination declares one.
    fn query(&self) -> Option<(String, String)> {
        let query = self.destination.status_query.as_ref()?;
        Some(("GET".to_owned(), under(&self.prefix, query.path.as_str())))
    }
}

/// A path supplied below a destination's prefix, joined with one slash between, as S-DOOR-07's egress joins it.
fn under(prefix: &str, path: &str) -> String {
    if path.is_empty() || path.starts_with('?') {
        return format!("{prefix}{path}");
    }
    format!("{}/{}", prefix.trim_end_matches('/'), path.trim_start_matches('/'))
}

/// A request's path and query as the far side read it.
fn target_of(request: &Request) -> String {
    request.target.clone()
}

/// What a look says when another look holds this invariant's state: it judges nothing then, and says so.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}

/// What broke, as this invariant names it.
const fn broken(invariant: &'static str, what: String) -> Broken {
    Broken { invariant, what }
}

/// A text field of a request's value.
fn text_field<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    let Value::Record(fields) = value else {
        return None;
    };
    fields.iter().find_map(|(held, value)| match value {
        Value::Text(text) if held.as_str() == name => Some(text.as_str()),
        _ => None,
    })
}

/// The destination its bundle declares by this name, and its endpoint's host and prefix.
fn declared<'a>(app: &'a App, name: &Name) -> Option<(&'a Destination, Option<String>, String)> {
    app.integrations.iter().find_map(|integration| match integration {
        Integration::Destination(destination) if destination.name == *name => {
            let (host, prefix) = match &destination.reach {
                Reach::Endpoint(endpoint) => (
                    Some(endpoint.host.as_str().to_owned()),
                    endpoint.path_prefix.as_str().to_owned(),
                ),
                Reach::ConnectionService { .. } => (None, String::new()),
            };
            Some((destination, host, prefix))
        }
        _ => None,
    })
}

/// The destinations a calling module of this app runs through, whose egress calls `inv_modules` judges.
fn of_a_module(app: &App) -> BTreeSet<&Name> {
    app.module_contracts
        .iter()
        .filter_map(|contract| match &contract.form {
            ModuleForm::Calling { destinations } => Some(destinations),
            ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => None,
        })
        .flatten()
        .collect()
}

/// The hosts an app's plain effects may reach, for an app whose moves ask any (`calls_out`): those of the destinations
/// its outside calls name (`outside_destinations`), and those of the others its bundle declares but one only a calling
/// module of it runs through. A destination both a calling module and an outside call name is read from the start, so a
/// request there is judged whether or not a look reads its commit, and a plain effect there is broken where a commit
/// asks it (`asked_in`).
fn effect_hosts(app: &App) -> Vec<String> {
    if !calls_out(app) {
        return vec![];
    }
    let (named, modules) = (outside_destinations(app), of_a_module(app));
    let read = |name: &Name| named.contains(name) || !modules.contains(name);
    app.integrations
        .iter()
        .filter_map(|integration| match integration {
            Integration::Destination(destination) if read(&destination.name) => {
                declared(app, &destination.name).and_then(|(_, host, _)| host)
            }
            _ => None,
        })
        .collect()
}

/// The effects one commit of this actor's log asks, each as it stores it, paired with the outside call at its turn
/// among the commit's follow-ons, which keep the order the commit stores them in; or why they don't pair.
fn asked_in(actor: &str, app: &App, commit: &CommitRecord) -> Result<Vec<Effect>, String> {
    let calls: Vec<(&Name, &Value, &OutcomePaths)> = commit
        .follow_ons
        .iter()
        .filter_map(|follow_on| match follow_on {
            Planned::OutsideCall {
                destination,
                request,
                paths,
            } => Some((destination, request, paths)),
            _ => None,
        })
        .collect();
    let stored = commit.effects_asked();
    if stored.len() != calls.len() {
        return Err(format!(
            "{actor} at position {}: its follow-ons ask {} outside call(s) and it stores {} effect(s)",
            commit.position,
            calls.len(),
            stored.len()
        ));
    }
    if stored.is_empty() {
        return Ok(vec![]);
    }
    let record = moved_record(actor, app, commit)?;
    let mut effects = vec![];
    for (step, (one, (destination, request, paths))) in stored.iter().zip(calls).enumerate() {
        if one.destination != *destination {
            return Err(format!(
                "{actor} at position {}: its effect {} names {} where its outside call at that turn names {}",
                commit.position,
                one.key,
                one.destination.as_str(),
                destination.as_str()
            ));
        }
        let Some((declared, host, prefix)) = declared(app, destination) else {
            return Err(format!(
                "{actor} at position {}: its effect {} goes to {}, which its bundle declares no destination",
                commit.position,
                one.key,
                destination.as_str()
            ));
        };
        if host.is_none() {
            return Err(format!(
                "{actor} at position {}: its effect {} goes to {}, which a connection service reaches: this judge reads \
                 the outside world's requests at a destination's own endpoint, and judges none of these",
                commit.position,
                one.key,
                destination.as_str()
            ));
        }
        if of_a_module(app).contains(destination) {
            return Err(format!(
                "{actor} at position {}: its effect {} goes to {}, which a calling module of its app runs through too: \
                 this judge tells a plain effect's requests from a module's egress calls by their host, so it can't \
                 tell them apart at such a destination",
                commit.position,
                one.key,
                destination.as_str()
            ));
        }
        if one.record.as_str() != record {
            return Err(format!(
                "{actor} at position {}: its effect {} is stored as record {}'s, where its move moved record {record}",
                commit.position,
                one.key,
                one.record.as_str()
            ));
        }
        let (Some(method), Some(path)) = (text_field(request, "method"), text_field(request, "path")) else {
            return Err(format!(
                "{actor} at position {}: its effect {}'s request names no method and path",
                commit.position, one.key
            ));
        };
        effects.push(Effect {
            key: one.key.clone(),
            actor: actor.to_owned(),
            position: commit.position,
            step,
            destination: declared.clone(),
            to: destination.as_str().to_owned(),
            host,
            prefix,
            labelled: one.may_repeat,
            record: record.clone(),
            method: method.to_owned(),
            path: path.to_owned(),
            paths: paths.clone(),
        });
    }
    Ok(effects)
}

/// The id of the record this commit's move moved, as the judge reads it from the commit itself, not from the label its
/// stored effects carry: the one record it wrote of the type that declares its action (a commit row names its action
/// by its name alone, so that is the one type that declares an action of that name). One it can't tell is an error.
fn moved_record(actor: &str, app: &App, commit: &CommitRecord) -> Result<String, String> {
    let mut types = app.actions.iter().filter(|action| action.name == commit.action);
    let (Some(action), None) = (types.next(), types.next()) else {
        return Err(format!(
            "{actor} at position {}: its action {} is declared by no one record type, so which record asked its \
             effects can't be told",
            commit.position,
            commit.action.as_str()
        ));
    };
    let mut written = commit.written.iter().filter(|one| one.record == action.record);
    match (written.next(), written.next()) {
        (Some(one), None) => Ok(one.id.as_str().to_owned()),
        _ => Err(format!(
            "{actor} at position {}: its move {} asks effects and wrote no one record of its type {}, so which record \
             asked them can't be told",
            commit.position,
            commit.action.as_str(),
            action.record.as_str()
        )),
    }
}

/// One log's commits, decoded, with the actor and node it is of.
struct Log {
    node: Option<u64>,
    actor: String,
    commits: Rc<Vec<CommitRecord>>,
    /// Each commit's row as the log holds it, by the commit's place among `commits`.
    rows: Vec<Vec<u8>>,
}

impl Log {
    /// The row this log holds at this position, as it holds it.
    fn row_at(&self, position: u64) -> Option<&[u8]> {
        let at = self.commits.iter().position(|commit| commit.position == position)?;
        self.rows.get(at).map(Vec::as_slice)
    }
}

impl Log {
    fn named(&self) -> String {
        self.node.map_or_else(
            || format!("{} in the bucket", self.actor),
            |node| format!("{} on node {node}", self.actor),
        )
    }
}

/// Each node's log of each actor whose app asks plain effects, as that node serves it, and each one an earlier look
/// could not read, decoded: a read that fails is kept for a later look, and a row that does not decode is broken.
fn served<'s>(seen: &'s dyn Sees, unread: &Unread) -> Result<Vec<(Log, &'s App)>, String> {
    let mut logs = vec![];
    for (node, actor, rows) in unread.look(seen, |_| None)? {
        let Some(app) = seen.app_served(&actor) else {
            continue;
        };
        if !calls_out(app) {
            continue;
        }
        // Each row decoded as `decode` decodes it, through what the run's looks decoded of this log before (`commits_of`).
        let (commits, failed) = seen.commits_of(node, &actor, &rows);
        if let Some((at, why)) = failed {
            return Err(format!("{actor} on node {node}: row {at} does not decode: {why:?}"));
        }
        let rows = rows.iter().map(|(_, row)| row.clone()).collect();
        logs.push((
            Log {
                node: Some(node),
                actor,
                commits,
                rows,
            },
            app,
        ));
    }
    Ok(logs)
}

/// This actor's log as the bucket's files rebuild it, its commits only. Those rows (`Observed::bucket_rows`, and
/// `Snapshot::rebuilt` at the end) are every row of the actor's store, and a read model's row is no commit: the kernel
/// stores `tail-from` beside the commits at every 32nd position (S-CLUSTER-06, `read_models::store_rows_of`). This
/// judge judges commits, so it keeps the rows under `LOG_PREFIX`, as `Observed::log_rows` reads a node's log and as the
/// audit's `log_of`, inv_grants' `confirmed` and inv_reads' end look read these same rows.
fn bucket_log(actor: &str, rows: &[temper_kernel::Row]) -> Result<Log, String> {
    let commits: Vec<_> = rows
        .iter()
        .filter(|(key, _)| key.starts_with(LOG_PREFIX))
        .cloned()
        .collect();
    decode(None, actor, &commits)
}

/// These rows of this actor's log, decoded.
fn decode(node: Option<u64>, actor: &str, rows: &[temper_kernel::Row]) -> Result<Log, String> {
    let mut commits = Vec::with_capacity(rows.len());
    let mut held = Vec::with_capacity(rows.len());
    for (at, (_, row)) in rows.iter().enumerate() {
        let commit = CommitRecord::from_row(row).map_err(|why| {
            let on = node.map_or_else(|| "in the bucket".to_owned(), |node| format!("on node {node}"));
            format!("{actor} {on}: row {at} does not decode: {why:?}")
        })?;
        commits.push(commit);
        held.push(row.clone());
    }
    Ok(Log {
        node,
        actor: actor.to_owned(),
        commits: Rc::new(commits),
        rows: held,
    })
}

/// Where one effect stands in a log read so far.
#[derive(Clone, Debug, Default)]
struct Journaled {
    started: u32,
    /// The holder's epoch each attempt started under, by its number (`EffectEntry::Started`).
    epochs: BTreeMap<u32, u64>,
    /// How each attempt ended, by its number.
    ended: BTreeMap<u32, AttemptEnd>,
    /// Each attempt whose status query is journaled, and whether it said done.
    queried: BTreeMap<u32, bool>,
    outcome: Option<EffectOutcome>,
}

/// What a log says of every effect it asks: each effect by its key, and where each stands.
#[derive(Debug, Default)]
struct Folded {
    effects: Vec<(String, Effect)>,
    journaled: BTreeMap<String, Journaled>,
}

impl Folded {
    fn effect(&self, key: &str) -> Option<&Effect> {
        self.effects
            .iter()
            .find(|(own, _)| own == key)
            .map(|(_, effect)| effect)
    }
}

/// Which promise a rule of a log is S-WORK-07's or S-DOOR-12's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clause {
    Work07,
    Egress12,
}

/// What [`fold`] made of each node's log at the last look that folded it, by its node and actor: the commits it was
/// served, the app it folded them by, the log it folded, and what came of it. A fold reads nothing but its log's node,
/// actor and commits, the app and the clause, which is one judge's own, so the same commits by the same app fold to the
/// same, and a look folds again only a log whose commits are not those (`commits_of` hands back the kept ones, the same
/// allocation, which this keeps alive, for rows as they were) or whose app is another. The log it folds is the one
/// this node's walk of it saw: where the commits now go on from those it folded last (`walk_goes_on`: they overlap,
/// each the same, or start just past them, at a checkpoint at their first, as a node serves its log once it took out
/// the commits before its checkpoint, S-LOG-10), those before their first stand before them, so an effect asked before
/// a trim and journaled after it is read with its ask; anything else is folded as served.
#[derive(Debug, Default)]
struct Folds(RefCell<BTreeMap<(u64, String), Fold>>);

/// One log's last fold: the commits it was served, the app it folded them by, the commits it folded, and what came of
/// it.
type Fold = (
    Rc<Vec<CommitRecord>>,
    App,
    Rc<Vec<CommitRecord>>,
    Result<Rc<Folded>, String>,
);

impl Folds {
    /// This node's log folded by this app, as [`fold`] folds it, from where this node's walk of it began.
    fn of(&self, seen: &dyn Sees, log: &Log, app: &App, clause: Clause) -> Result<Rc<Folded>, String> {
        let (Some(node), Ok(mut kept)) = (log.node, self.0.try_borrow_mut()) else {
            return fold(log, app, clause).map(Rc::new);
        };
        let key = (node, log.actor.clone());
        let walked = match kept.get(&key) {
            Some((commits, by, _, folded)) if Rc::ptr_eq(commits, &log.commits) && by == app => return folded.clone(),
            Some((_, _, walked, _)) => Some(Rc::clone(walked)),
            None => None,
        };
        let at = |one: &CommitRecord| Some(one.position);
        let goes_on = walked.as_ref().and_then(|walked| {
            walk_goes_on(
                (walked.as_slice(), log.commits.as_slice()),
                (at, at),
                |walked, now| walked == now,
                || checkpoints_of(seen, (node, &log.actor), log.commits.first()),
            )
        });
        let commits = match (walked, goes_on) {
            (Some(walked), Some((kept, from))) if kept > from => {
                let before = walked.iter().take(kept.saturating_sub(from));
                Rc::new(before.chain(log.commits.iter()).cloned().collect())
            }
            _ => Rc::clone(&log.commits),
        };
        // A fold reads a log's node, actor and commits, never its rows.
        let whole = Log {
            node: log.node,
            actor: log.actor.clone(),
            commits: Rc::clone(&commits),
            rows: vec![],
        };
        let folded = fold(&whole, app, clause).map(Rc::new);
        kept.insert(key, (Rc::clone(&log.commits), app.clone(), commits, folded.clone()));
        folded
    }
}

/// One log, folded in order and held to each rule of the clause asked; the first a commit breaks, named.
fn fold(log: &Log, app: &App, clause: Clause) -> Result<Folded, String> {
    let mut folded = Folded::default();
    let named = log.named();
    for commit in log.commits.iter() {
        let at = commit.position;
        let asked = asked_in(&log.actor, app, commit);
        let asked = match (asked, clause) {
            (Ok(asked), _) => asked,
            (Err(why), Clause::Work07) => return Err(why),
            (Err(_), Clause::Egress12) => vec![],
        };
        for effect in asked {
            // The label is the destination's mark, read from the bundle: one that does not honour the key may repeat.
            if clause == Clause::Egress12 && effect.labelled == effect.destination.honours_keys {
                return Err(format!(
                    "{named} at position {at}: effect {} to {} is labelled may repeat {}, where its destination {} \
                     keys",
                    effect.key,
                    effect.to,
                    effect.labelled,
                    if effect.destination.honours_keys {
                        "honours"
                    } else {
                        "honours no"
                    }
                ));
            }
            if clause == Clause::Work07 && folded.effect(&effect.key).is_some() {
                return Err(format!(
                    "{named} at position {at}: effect {} is asked a second time",
                    effect.key
                ));
            }
            folded.journaled.entry(effect.key.clone()).or_default();
            folded.effects.push((effect.key.clone(), effect));
        }
        for entry in &commit.effect_journal {
            journal(&mut folded, (&named, commit), entry, clause)?;
        }
    }
    Ok(folded)
}

/// One entry of a commit's effect journal, held to the clause's rules, and folded in.
fn journal(
    folded: &mut Folded,
    (named, commit): (&str, &CommitRecord),
    entry: &EffectEntry,
    clause: Clause,
) -> Result<(), String> {
    let at = commit.position;
    let key = match entry {
        EffectEntry::Started { key, .. }
        | EffectEntry::Ended { key, .. }
        | EffectEntry::Queried { key, .. }
        | EffectEntry::Outcome { key, .. } => key.clone(),
    };
    let Some(effect) = folded.effect(&key).cloned() else {
        return match clause {
            Clause::Work07 => Err(format!(
                "{named} at position {at}: journals effect {key}, which no commit at or before it asks"
            )),
            Clause::Egress12 => Ok(()),
        };
    };
    // The first effect its record asked before it that has no outcome yet, if one has none.
    let waits_behind: Option<String> = folded
        .effects
        .iter()
        .take_while(|(own, _)| *own != key)
        .filter(|(_, other)| other.record == effect.record)
        .map(|(own, _)| own)
        .find(|own| folded.journaled.get(*own).is_none_or(|one| one.outcome.is_none()))
        .cloned();
    let at_most_once = effect.destination.at_most_once;
    let queries = effect.destination.status_query.is_some() && !at_most_once;
    let Some(journaled) = folded.journaled.get_mut(&key) else {
        return Ok(());
    };
    if journaled.outcome.is_some() {
        let done = journaled.queried.values().any(|done| *done);
        return match (clause, entry) {
            (Clause::Work07, _) => Err(format!(
                "{named} at position {at}: journals {entry:?} of effect {key} after its final outcome"
            )),
            (Clause::Egress12, EffectEntry::Started { attempt, .. }) if done => Err(format!(
                "{named} at position {at}: effect {key} starts attempt {attempt} after its destination's done answer \
                 was journaled as its outcome"
            )),
            (Clause::Egress12, _) => Ok(()),
        };
    }
    match (entry, clause) {
        (EffectEntry::Started { attempt, .. }, Clause::Work07) => {
            if *attempt != journaled.started.saturating_add(1) {
                return Err(format!(
                    "{named} at position {at}: effect {key} starts attempt {attempt} after {} started",
                    journaled.started
                ));
            }
            if journaled.started > 0 && !journaled.ended.contains_key(&journaled.started) {
                return Err(format!(
                    "{named} at position {at}: effect {key} starts attempt {attempt} while attempt {} has no end",
                    journaled.started
                ));
            }
            if at_most_once && *attempt > 1 {
                return Err(format!(
                    "{named} at position {at}: effect {key} to {}, which declares at most once, starts attempt {attempt}",
                    effect.to
                ));
            }
            if let Some(earlier) = &waits_behind {
                return Err(format!(
                    "{named} at position {at}: effect {key} of record {} starts attempt {attempt} while effect \
                     {earlier}, which its record asked before it, has no outcome",
                    effect.record
                ));
            }
        }
        (EffectEntry::Started { attempt, .. }, Clause::Egress12) => {
            let last = attempt.saturating_sub(1);
            if journaled.queried.get(&last) == Some(&true) {
                return Err(format!(
                    "{named} at position {at}: effect {key} starts attempt {attempt} after the status query of attempt \
                     {last} was journaled done"
                ));
            }
            if queries
                && last > 0
                && journaled.ended.get(&last) == Some(&AttemptEnd::Unknown)
                && !journaled.queried.contains_key(&last)
            {
                return Err(format!(
                    "{named} at position {at}: effect {key} to {} starts attempt {attempt} after attempt {last} \
                     ended unknown, and no status query of it is journaled before",
                    effect.to
                ));
            }
        }
        (EffectEntry::Ended { attempt, end, .. }, Clause::Work07) => {
            if *attempt != journaled.started || journaled.ended.contains_key(attempt) {
                return Err(format!(
                    "{named} at position {at}: effect {key} journals attempt {attempt} ended {end:?}, where attempt {} \
                     is the one started and {} ended",
                    journaled.started,
                    journaled.ended.len()
                ));
            }
        }
        (EffectEntry::Queried { attempt, .. }, Clause::Egress12) => {
            if !queries {
                return Err(format!(
                    "{named} at position {at}: journals a status query of effect {key}, whose destination {} {}",
                    effect.to,
                    if at_most_once {
                        "declares at most once, which wins"
                    } else {
                        "declares no status query"
                    }
                ));
            }
            if journaled.ended.get(attempt) != Some(&AttemptEnd::Unknown) || journaled.queried.contains_key(attempt) {
                return Err(format!(
                    "{named} at position {at}: journals a status query of effect {key}'s attempt {attempt}, which \
                     ended {:?}, with {} query of it before",
                    journaled.ended.get(attempt),
                    if journaled.queried.contains_key(attempt) {
                        "a"
                    } else {
                        "no"
                    }
                ));
            }
        }
        (EffectEntry::Outcome { outcome, .. }, Clause::Work07) => {
            if journaled.started > 0 && !journaled.ended.contains_key(&journaled.started) {
                return Err(format!(
                    "{named} at position {at}: effect {key} comes to {outcome:?} while attempt {} has no end",
                    journaled.started
                ));
            }
            if at_most_once
                && journaled.ended.get(&journaled.started) == Some(&AttemptEnd::Transient)
                && *outcome != EffectOutcome::Failed
            {
                return Err(format!(
                    "{named} at position {at}: effect {key} to {}, at most once, ended transient and comes to \
                     {outcome:?}, not failed",
                    effect.to
                ));
            }
            let path = match outcome {
                EffectOutcome::Answered => &effect.paths.applied,
                EffectOutcome::Failed => &effect.paths.failed,
                EffectOutcome::Refused => &effect.paths.refused,
                EffectOutcome::Unknown => &effect.paths.unknown,
            };
            let fed = commit.cause.of_move() == Some(Cause::EffectAnswer);
            if !fed || path.as_ref().is_some_and(|path| *path != commit.action) {
                return Err(format!(
                    "{named} at position {at}: effect {key}'s outcome {outcome:?} is journaled with {} ({:?}), not the \
                     move its path declares, {path:?}, by the effect's answer",
                    commit.action.as_str(),
                    commit.cause
                ));
            }
        }
        (EffectEntry::Outcome { outcome, .. }, Clause::Egress12) => {
            if journaled.started == 0 {
                return Err(format!(
                    "{named} at position {at}: effect {key} to {} comes to {outcome:?} with no attempt begun: every \
                     outside effect a committed move asks for reaches the egress adapter at least once, unless every attempt it \
                     may make was journaled by a holder lost before its send",
                    effect.to
                ));
            }
            let done = journaled.queried.values().any(|done| *done);
            if done && !matches!(outcome, EffectOutcome::Answered | EffectOutcome::Failed) {
                return Err(format!(
                    "{named} at position {at}: effect {key} comes to {outcome:?} after its status query was journaled \
                     done"
                ));
            }
            if at_most_once
                && journaled.ended.get(&journaled.started) == Some(&AttemptEnd::Unknown)
                && *outcome != EffectOutcome::Unknown
            {
                return Err(format!(
                    "{named} at position {at}: effect {key} to {}, at most once, ended unknown and comes to \
                     {outcome:?}, not its final unknown",
                    effect.to
                ));
            }
        }
        (EffectEntry::Ended { .. } | EffectEntry::Queried { .. }, _) => {}
    }
    match entry {
        EffectEntry::Started { attempt, epoch, .. } => {
            journaled.started = journaled.started.max(*attempt);
            journaled.epochs.insert(*attempt, *epoch);
        }
        EffectEntry::Ended { attempt, end, .. } => {
            journaled.ended.insert(*attempt, *end);
        }
        EffectEntry::Queried { attempt, done, .. } => {
            journaled.queried.insert(*attempt, *done);
        }
        EffectEntry::Outcome { outcome, .. } => journaled.outcome = Some(*outcome),
    }
    Ok(())
}

/// Each key's effect among these logs, the same at every log that asks it: one key is one effect's, at one position and
/// step of one actor's log (S-WORK-07: a digest of the actor, the move's key, the position and the step).
fn keep_effects(known: &mut BTreeMap<String, Effect>, folded: &Folded, clause: Clause) -> Result<(), String> {
    for (key, effect) in &folded.effects {
        match known.get(key) {
            Some(held)
                if clause == Clause::Work07
                    && (held.actor != effect.actor || held.position != effect.position || held.step != effect.step) =>
            {
                return Err(format!(
                    "effect key {key} is asked by {} at position {} (effect {}) and by {} at position {} (effect {})",
                    held.actor, held.position, held.step, effect.actor, effect.position, effect.step
                ));
            }
            Some(_) => {}
            None => {
                known.insert(key.clone(), effect.clone());
            }
        }
    }
    Ok(())
}

/// Each start this holder's log shows that it did not at the last look that read it there, the same node holding the
/// actor at every look since, held to the retry bound on the simulator's clock (`resend_past`): such a start was
/// journaled by that holder after that look. A holder's first look as holder takes the bucket's start counts then
/// (`open_holders`), since the new holder journals nothing before it holds. A start first shown on another node is judged
/// by its attempt as heard alone.
fn judge_starts(so_far: &mut HeardSoFar, (node, actor): (u64, &str), folded: &Folded, now: u64) -> Result<(), String> {
    let started: BTreeMap<String, u32> = folded
        .journaled
        .iter()
        .map(|(key, journaled)| (key.clone(), journaled.started))
        .collect();
    if let Some(before) = so_far.held.get(actor)
        && before.node == node
    {
        for (key, started_now) in &started {
            let was = before.started.get(key).copied().unwrap_or(0);
            if *started_now <= was {
                continue;
            }
            let Some(effect) = so_far.effects.get(key) else {
                continue;
            };
            if let Some(past) = resend_past(effect, (*started_now, before.wall), so_far.asked_seen.get(key).copied()) {
                return Err(format!(
                    "{actor} on node {node}: effect {key} to {} begins attempt {started_now} no earlier than {past}",
                    effect.to
                ));
            }
            let timed = usize::try_from(started_now.saturating_sub(was)).unwrap_or(usize::MAX);
            so_far.counts.starts_timed = so_far.counts.starts_timed.saturating_add(timed);
        }
    }
    so_far.held.insert(
        actor.to_owned(),
        Holder {
            node,
            wall: now,
            started,
        },
    );
    Ok(())
}

/// Whether an attempt of this effect that began no earlier than `began`, on the simulator's clock, is a resend past
/// SPEC's bound, and by how much: a resend (S-WORK-07: "retried ... up to a stated bound that ends inside the dedup
/// window ... and inside the time the destination declares its target keeps keys") begins within the shorter of the
/// dedup window and what its target keeps keys for of its asking commit, which no look saw in the bucket before
/// `asked`, as production counts both. A first attempt is bound by neither: S-DOOR-12 has every effect reach the egress adapter
/// at least once, and its keeps-keys time "bounds resends" (decision 164 (j): an effect reaches its egress at least once).
/// Whether keeps-keys counts from the first attempt instead waits for Sesh (run/held-for-sesh.md).
fn resend_past(effect: &Effect, (attempt, began): (u32, u64), asked: Option<u64>) -> Option<String> {
    let asked = asked?;
    if attempt < 2 {
        return None;
    }
    let kept = window_of(effect);
    let since = began.saturating_sub(asked);
    (since > kept).then(|| {
        format!(
            "{since} ms, on a clock with no skew, after the first look that saw its asking commit as the bucket holds \
             it: past the {kept} ms its target keeps keys (or the dedup window)"
        )
    })
}

/// Whether this effect's first attempt can no longer go out, where the bucket holds `last` starts of it: one holder
/// (one epoch) journaled the first and the last, so the first's step ended before the last began; or the process that
/// held the actor under the first's epoch, as a look first saw it serving there (`served_at`), is gone (its node down,
/// or started again since). A first attempt whose holder no look saw serving may still go out.
fn first_is_over(
    journaled: &Journaled,
    (actor, last): (&str, u32),
    seen: &Observed<'_>,
    served_at: &BTreeMap<(String, u64), (u64, Option<u64>)>,
) -> bool {
    let (Some(first), Some(later)) = (journaled.epochs.get(&1), journaled.epochs.get(&last)) else {
        return false;
    };
    if first == later {
        return true;
    }
    served_at
        .get(&(actor.to_owned(), *first))
        .is_some_and(|(node, life)| life.is_none() || seen.life(*node) != *life)
}

/// The resend window of an effect (`resend_past`): the shorter of the dedup window and what its target keeps keys for.
fn window_of(effect: &Effect) -> u64 {
    effect
        .destination
        .keeps_keys_for
        .map_or(DEDUP_WINDOW_MS, |kept| kept.0.min(DEDUP_WINDOW_MS))
}

/// Each holder of an actor whose app asks effects that this invariant keeps no record of yet, at its first look as
/// holder: its start counts are what the bucket's files rebuild then, and the time is the look before, since a holder
/// journals nothing of an actor before it holds it and a start is confirmed only through the bucket.
fn open_holders(seen: &Observed<'_>, so_far: &mut HeardSoFar, holders: &BTreeSet<(u64, String)>) -> Result<(), String> {
    for (node, actor) in holders {
        if so_far.held.contains_key(actor) {
            continue;
        }
        let Some(app) = seen.app_served(actor).filter(|app| calls_out(app)) else {
            continue;
        };
        let rows = seen
            .bucket_rows(actor)
            .map_err(|why| format!("{actor}: the bucket's files do not rebuild: {why}"))?
            .unwrap_or_default();
        so_far.counts.rebuilds = so_far.counts.rebuilds.saturating_add(1);
        let log = bucket_log(actor, &rows)?;
        let folded = fold(&log, app, Clause::Work07)?;
        keep_effects(&mut so_far.effects, &folded, Clause::Work07)?;
        first_seen(so_far, (&log, &folded), seen.wall_ms());
        let started = folded
            .journaled
            .iter()
            .map(|(key, journaled)| (key.clone(), journaled.started))
            .collect();
        so_far.counts.opened_from_the_bucket = so_far.counts.opened_from_the_bucket.saturating_add(1);
        let wall = so_far.last_wall;
        so_far.held.insert(
            actor.clone(),
            Holder {
                node: *node,
                wall,
                started,
            },
        );
    }
    Ok(())
}

/// Each start these logs show, each counted once over the run.
fn seen_starts(so_far: &mut HeardSoFar, folded: &Folded) {
    for (key, journaled) in &folded.journaled {
        for attempt in 1..=journaled.started {
            so_far.seen_starts.insert((key.clone(), attempt));
        }
    }
}

/// Each effect the bucket's rebuilt log asks that no look saw asked there before: its bound's time is the look of its
/// holder's log that showed the very row the bucket now holds at its asking commit's position, if one did, and now if
/// none did.
fn first_seen(so_far: &mut HeardSoFar, (log, folded): (&Log, &Folded), now: u64) {
    for (key, effect) in &folded.effects {
        if so_far.asked_seen.contains_key(key) {
            continue;
        }
        let in_bucket = log.row_at(effect.position);
        let seen_at = in_bucket.and_then(|bucket| {
            so_far
                .asked_rows
                .get(key)?
                .iter()
                .find(|(row, _)| row.as_slice() == bucket)
                .map(|(_, at)| *at)
        });
        let when = match seen_at {
            Some(at) => {
                so_far.anchor_slack.push(now.saturating_sub(at));
                let first = so_far.asked_in_any_log.get(key).copied().unwrap_or(at);
                so_far.holder_lag.push(at.saturating_sub(first));
                at
            }
            None => now,
        };
        so_far.asked_seen.insert(key.clone(), when);
    }
}

/// Each effect this readable log asks whose asking commit the bucket has not been seen holding yet: the row this log
/// holds at its position, with this look's time if no look showed that row before, whichever node's log it is.
fn seen_in_a_log(so_far: &mut HeardSoFar, (log, folded): (&Log, &Folded), now: u64) {
    for (key, effect) in &folded.effects {
        if so_far.asked_seen.contains_key(key) {
            continue;
        }
        let Some(row) = log.row_at(effect.position) else {
            continue;
        };
        let rows = so_far.asked_rows.entry(key.clone()).or_default();
        if !rows.iter().any(|(kept, _)| kept.as_slice() == row) {
            rows.push((row.to_vec(), now));
        }
    }
}

/// The one key a request carries, or why it carries none.
fn key_of(request: &Request) -> Result<&str, String> {
    match request.header(KEY_HEADER).as_slice() {
        [one] => Ok(one),
        many => Err(format!(
            "{} {} to {:?} carries {} {KEY_HEADER} header(s), where every attempt and query carries its effect's one \
             stored key",
            request.method,
            target_of(request),
            request.tls_name,
            many.len()
        )),
    }
}

/// Whether this request is its effect's attempt (`Some(true)`), its status query (`Some(false)`), or neither.
fn shape_of(effect: &Effect, request: &Request) -> Result<bool, String> {
    let heard = (request.method.to_ascii_uppercase(), target_of(request));
    let (attempt, query) = (effect.attempt(), effect.query());
    if query.as_ref() == Some(&attempt) {
        return Err(format!(
            "effect at {} position {}: its attempt and its status query are one request, {attempt:?}, so the outside \
             world's log can't tell them apart",
            effect.actor, effect.position
        ));
    }
    if request.tls_name != effect.host {
        return Err(format!(
            "{} {} under an effect's key went to {:?}, not its destination {}'s {:?}",
            request.method, heard.1, request.tls_name, effect.to, effect.host
        ));
    }
    if heard == attempt {
        return Ok(true);
    }
    if query.as_ref() == Some(&heard) {
        return Ok(false);
    }
    Err(format!(
        "{} {} to {:?} carries effect {}'s key at position {} and is neither its attempt {attempt:?} nor its status \
         query {query:?}",
        request.method, heard.1, request.tls_name, effect.actor, effect.position
    ))
}

impl Invariant for EffectsRunAfterTheCommit {
    fn name(&self) -> &'static str {
        "effects_run_after_the_commit"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-WORK-07", "S-DOOR-08"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let name = self.name();
        let logs = served(seen, &self.unread).map_err(|what| broken(name, what))?;
        let mut so_far = self.heard.try_borrow_mut().map_err(|_| broken(name, in_use()))?;
        let now = seen.wall_ms();
        // Which node holds each actor now, read at every look once a log of an actor asking effects has been read; a
        // holder that no longer holds its actor loses what was kept of its log.
        let holders: BTreeSet<(u64, String)> = if logs.is_empty() && so_far.held.is_empty() && so_far.effects.is_empty()
        {
            BTreeSet::new()
        } else {
            seen.nodes()
                .into_iter()
                .flat_map(|node| seen.holding(node).into_iter().map(move |actor| (node, actor)))
                .collect()
        };
        so_far
            .held
            .retain(|actor, holder| holders.contains(&(holder.node, actor.clone())));
        if !holders.is_empty() {
            for node in seen.nodes() {
                let life = seen.life(node);
                for (actor, epoch) in seen.serving(node) {
                    so_far.served_at.entry((actor, epoch)).or_insert((node, life));
                }
            }
        }
        open_holders(seen, &mut so_far, &holders).map_err(|what| broken(name, what))?;
        for (log, app) in &logs {
            let folded = self
                .folds
                .of(seen, log, app, Clause::Work07)
                .map_err(|what| broken(name, what))?;
            keep_effects(&mut so_far.effects, &folded, Clause::Work07).map_err(|what| broken(name, what))?;
            seen_starts(&mut so_far, &folded);
            for (key, _) in &folded.effects {
                so_far.asked_in_any_log.entry(key.clone()).or_insert(now);
            }
            seen_in_a_log(&mut so_far, (log, &folded), now);
            if let Some(node) = log.node
                && holders.contains(&(node, log.actor.clone()))
            {
                // An effect its holder's log asks that no look has seen in the bucket yet: the bucket is read for it at
                // each such look, so the bound's time is the first look its asking commit is there.
                if folded
                    .effects
                    .iter()
                    .any(|(key, _)| !so_far.asked_seen.contains_key(key))
                {
                    let rows = seen
                        .bucket_rows(&log.actor)
                        .map_err(|why| {
                            broken(name, format!("{}: the bucket's files do not rebuild: {why}", log.actor))
                        })?
                        .unwrap_or_default();
                    so_far.counts.rebuilds = so_far.counts.rebuilds.saturating_add(1);
                    let bucket_log = bucket_log(&log.actor, &rows).map_err(|what| broken(name, what))?;
                    let in_bucket = fold(&bucket_log, app, Clause::Work07).map_err(|what| broken(name, what))?;
                    keep_effects(&mut so_far.effects, &in_bucket, Clause::Work07).map_err(|what| broken(name, what))?;
                    first_seen(&mut so_far, (&bucket_log, &in_bucket), now);
                }
                judge_starts(&mut so_far, (node, &log.actor), &folded, now).map_err(|what| broken(name, what))?;
            }
        }
        so_far.counts.effects = so_far.effects.len();
        so_far.counts.starts_seen = so_far.seen_starts.len();
        so_far.last_wall = now;
        let heard = seen.outside_heard();
        let new = heard.get(so_far.judged..).unwrap_or_default().to_vec();
        if new.is_empty() {
            return Ok(());
        }
        let hosts = hosts_of(seen);
        // Each actor's log as the bucket rebuilds it at this step, read once, and only for a request that needs it.
        let mut bucket: BTreeMap<String, Folded> = BTreeMap::new();
        for request in &new {
            so_far.judged = so_far.judged.saturating_add(1);
            let at_an_effects_host = request.tls_name.as_ref().is_some_and(|host| hosts.contains(host));
            let key = match key_of(request) {
                Ok(key) => key.to_owned(),
                Err(_) if !at_an_effects_host => continue,
                Err(why) => return Err(broken(name, why)),
            };
            if !at_an_effects_host && !so_far.effects.contains_key(&key) {
                continue;
            }
            let actor = match so_far.effects.get(&key) {
                Some(effect) => Some(effect.actor.clone()),
                None => self.found_in_the_bucket(seen, &key, &mut bucket, &mut so_far)?,
            };
            let Some(actor) = actor else {
                return Err(broken(
                    name,
                    format!(
                        "the outside world heard {} {} to {:?} under key {key}, which no commit the bucket holds asks: \
                         an effect performed before its move's commit was confirmed",
                        request.method,
                        target_of(request),
                        request.tls_name
                    ),
                ));
            };
            let in_bucket = self.rebuilt(seen, &actor, &mut bucket, &mut so_far)?;
            let Some(effect) = in_bucket.effect(&key).cloned() else {
                return Err(broken(
                    name,
                    format!(
                        "the outside world heard {} {} under key {key} of {actor}'s effect, and the bucket holds no \
                         commit that asks it yet: an effect performed before its move's commit was confirmed",
                        request.method,
                        target_of(request)
                    ),
                ));
            };
            if !shape_of(&effect, request).map_err(|what| broken(name, what))? {
                so_far.counts.queries = so_far.counts.queries.saturating_add(1);
                continue;
            }
            let attempts = so_far.attempts.entry(key.clone()).or_default();
            *attempts = attempts.saturating_add(1);
            let heard_attempts = *attempts;
            so_far.counts.attempts = so_far.counts.attempts.saturating_add(1);
            let started = in_bucket.journaled.get(&key).map_or(0, |one| one.started);
            if heard_attempts > started {
                return Err(broken(
                    name,
                    format!(
                        "the outside world heard attempt {heard_attempts} of {actor}'s effect {key} to {} while the \
                         bucket holds {started} start(s) of it: an attempt sent before its start was confirmed, or \
                         sent twice",
                        effect.to
                    ),
                ));
            }
            // The retry bound, on the simulator's own clock (`resend_past`): an attempt reaches its target within its
            // destination's deadline of its send, or not at all, so one heard now was sent no earlier than a deadline
            // ago. Every attempt past the first is held to it, measured from the effect's first ask, whether or not an
            // earlier attempt was heard. The count heard says which attempt a request is at the least (it is no more
            // than the starts the bucket holds, as the red above holds), and one heard while the bucket holds more
            // starts is held as the last of them where the first can no longer go out (`first_is_over`: one holder
            // journaled both, or the first's holder's process is gone), so it is a resend after an attempt that never
            // went out (a holder lost before its send, a key that would not read, a send past its window: DST-FINDINGS
            // 228 and decision 212). A replaced holder still running may send its first attempt after the new holder's
            // later start, with no window (S-WORK-07's Why: "No fence can stop a stalled holder's send"; S-DOOR-12), so
            // a first attempt that may still go out is held as the count heard says. A red here may also be 228's edge
            // left open: a later start on a clock behind the asker's, by a takeover or a step back, up to 8,000 ms of
            // skew against a 1,000 ms deadline.
            let began = now.saturating_sub(effect.destination.deadline.0);
            let first_over = in_bucket
                .journaled
                .get(&key)
                .is_some_and(|one| first_is_over(one, (&actor, started), seen, &so_far.served_at));
            let attempt = if heard_attempts < started && first_over {
                started
            } else {
                heard_attempts
            };
            let asked = so_far.asked_seen.get(&key).copied();
            if let Some(asked) = asked.filter(|_| attempt > 1) {
                so_far.counts.resends_checked = so_far.counts.resends_checked.saturating_add(1);
                // Begun in the last quarter of its window, by the lower bound on when it began.
                let late = began.saturating_sub(asked).saturating_mul(4) >= window_of(&effect).saturating_mul(3);
                so_far.counts.resends_late = so_far.counts.resends_late.saturating_add(usize::from(late));
            }
            if let Some(past) = resend_past(&effect, (attempt, began), asked) {
                let held_as = if attempt > heard_attempts {
                    format!(
                        ", held as attempt {attempt}: the bucket holds {started} start(s) of it and its first can no \
                         longer go out (one holder journaled both, or the first's holder's process is gone), so a red \
                         here may also be the later start's lateness in true time (DST-FINDINGS 228, left open)"
                    )
                } else {
                    String::new()
                };
                return Err(broken(
                    name,
                    format!(
                        "the outside world heard attempt {heard_attempts} of {actor}'s effect {key} to {}{held_as}, \
                         sent no earlier than its {} ms deadline before: {past}",
                        effect.to, effect.destination.deadline.0
                    ),
                ));
            }
            if effect.destination.at_most_once && heard_attempts > 1 {
                return Err(broken(
                    name,
                    format!(
                        "the outside world heard {heard_attempts} attempts of {actor}'s effect {key} to {}, which \
                         declares at most once",
                        effect.to
                    ),
                ));
            }
        }
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        let name = self.name();
        let logs = served(seen, &self.unread).map_err(|what| broken(name, what))?;
        let mut so_far = self.heard.try_borrow_mut().map_err(|_| broken(name, in_use()))?;
        for (log, app) in &logs {
            let folded = self
                .folds
                .of(seen, log, app, Clause::Work07)
                .map_err(|what| broken(name, what))?;
            keep_effects(&mut so_far.effects, &folded, Clause::Work07).map_err(|what| broken(name, what))?;
            so_far.counts.outcomes = so_far
                .counts
                .outcomes
                .max(folded.journaled.values().filter(|one| one.outcome.is_some()).count());
        }
        // Each actor a caller asked of whose app asks effects, as the bucket's files rebuild it at the end, held to the
        // same rules: so a log no look read, and no heard request brought in from the bucket, is judged too.
        for actor in seen.actors() {
            let Some(app) = seen.app_served(actor).filter(|app| calls_out(app)) else {
                continue;
            };
            let rows = seen
                .rebuilt(actor)
                .map_err(|why| {
                    broken(
                        name,
                        format!("{actor}: the bucket's files do not rebuild at the end: {why}"),
                    )
                })?
                .unwrap_or_default();
            let log = bucket_log(actor, &rows).map_err(|what| broken(name, what))?;
            let folded = fold(&log, app, Clause::Work07).map_err(|what| broken(name, what))?;
            keep_effects(&mut so_far.effects, &folded, Clause::Work07).map_err(|what| broken(name, what))?;
        }
        self.unread.none_left().map_err(|what| broken(name, what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(so_far) = self.heard.try_borrow() else {
            return vec![];
        };
        let Counts {
            effects,
            attempts,
            resends_checked,
            ..
        } = so_far.counts;
        vec![
            ("effects", len_of(effects)),
            ("attempts the outside world heard", len_of(attempts)),
            (
                "resends the outside world heard held to their window",
                len_of(resends_checked),
            ),
        ]
    }
    fn counted(&self) -> Option<String> {
        let Ok(so_far) = self.heard.try_borrow() else {
            return Some(in_use());
        };
        let Counts {
            queries,
            outcomes,
            rebuilds,
            starts_timed,
            starts_seen,
            opened_from_the_bucket,
            resends_late,
            ..
        } = so_far.counts;
        let mut slack = so_far.anchor_slack.clone();
        slack.sort_unstable();
        let (most, middle) = (
            slack.last().copied().unwrap_or(0),
            slack.get(slack.len() / 2).copied().unwrap_or(0),
        );
        let matched = slack.len();
        let mut lag = so_far.holder_lag.clone();
        lag.sort_unstable();
        let (lag_most, lag_middle) = (
            lag.last().copied().unwrap_or(0),
            lag.get(lag.len() / 2).copied().unwrap_or(0),
        );
        Some(format!(
            "{outcomes} outcome(s) in one log at the end, {resends_late} resend(s) heard begun, by the judge's lower \
             bound, in the last quarter of their window, {starts_timed} of {starts_seen} start(s) seen timed on their \
             holder ({opened_from_the_bucket} holder(s) opened from the bucket), and {queries} query(ies) the outside \
             world heard, each against the bucket ({rebuilds} rebuild(s)); {matched} bound time(s) taken from a log's \
             look at the row the bucket later held, the bucket {most} ms later at most, {middle} ms at the median, and \
             that look {lag_most} ms at most, {lag_middle} ms at the median, after some node's log first showed the \
             effect"
        ))
    }
}

impl EffectsRunAfterTheCommit {
    /// This actor's log as the bucket rebuilds it at this step, folded, read once a step.
    fn rebuilt<'a>(
        &self,
        seen: &Observed<'_>,
        actor: &str,
        bucket: &'a mut BTreeMap<String, Folded>,
        so_far: &mut HeardSoFar,
    ) -> Result<&'a Folded, Broken> {
        let name = self.name();
        if !bucket.contains_key(actor) {
            let rows = seen
                .bucket_rows(actor)
                .map_err(|why| broken(name, format!("{actor}: the bucket's files do not rebuild: {why}")))?
                .unwrap_or_default();
            so_far.counts.rebuilds = so_far.counts.rebuilds.saturating_add(1);
            let log = bucket_log(actor, &rows).map_err(|what| broken(name, what))?;
            let app = seen
                .app_served(actor)
                .ok_or_else(|| broken(name, format!("{actor}: no app the storm loaded serves it")))?;
            let folded = fold(&log, app, Clause::Work07).map_err(|what| broken(name, what))?;
            keep_effects(&mut so_far.effects, &folded, Clause::Work07).map_err(|what| broken(name, what))?;
            first_seen(so_far, (&log, &folded), seen.wall_ms());
            bucket.insert(actor.to_owned(), folded);
        }
        bucket
            .get(actor)
            .ok_or_else(|| broken(name, format!("{actor}: its rebuilt log was not kept")))
    }

    /// The actor whose log in the bucket asks this key, among every actor a caller asked of whose app asks plain
    /// effects, if any does at this step.
    fn found_in_the_bucket(
        &self,
        seen: &Observed<'_>,
        key: &str,
        bucket: &mut BTreeMap<String, Folded>,
        so_far: &mut HeardSoFar,
    ) -> Result<Option<String>, Broken> {
        let candidates: BTreeSet<String> = seen
            .actors()
            .iter()
            .filter(|actor| seen.app_served(actor).is_some_and(calls_out))
            .cloned()
            .collect();
        for actor in candidates {
            if self.rebuilt(seen, &actor, bucket, so_far)?.effect(key).is_some() {
                return Ok(Some(actor));
            }
        }
        Ok(None)
    }
}

/// The hosts plain effects reach: those every app a caller asked of declares for them (`effect_hosts`).
fn hosts_of(seen: &dyn Sees) -> BTreeSet<String> {
    seen.actors()
        .iter()
        .filter_map(|actor| seen.app_served(actor))
        .flat_map(effect_hosts)
        .collect()
}

impl Invariant for EffectsThatMayRepeatSaySo {
    fn name(&self) -> &'static str {
        "effects_that_may_repeat_say_so"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-DOOR-12"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let name = self.name();
        let logs = served(seen, &self.unread).map_err(|what| broken(name, what))?;
        let mut so_far = self.heard.try_borrow_mut().map_err(|_| broken(name, in_use()))?;
        for (log, app) in &logs {
            let folded = self
                .folds
                .of(seen, log, app, Clause::Egress12)
                .map_err(|what| broken(name, what))?;
            keep_effects(&mut so_far.effects, &folded, Clause::Egress12).map_err(|what| broken(name, what))?;
        }
        so_far.counts.effects = so_far.effects.len();
        let heard = seen.outside_heard();
        let mut new: Vec<Waiting> = std::mem::take(&mut so_far.waiting);
        let fresh = heard.get(so_far.judged..).unwrap_or_default();
        let hosts = if fresh.is_empty() {
            BTreeSet::new()
        } else {
            hosts_of(seen)
        };
        for request in fresh {
            so_far.judged = so_far.judged.saturating_add(1);
            let Ok(key) = key_of(request) else {
                continue;
            };
            let at_an_effects_host = request.tls_name.as_ref().is_some_and(|host| hosts.contains(host));
            if at_an_effects_host || so_far.effects.contains_key(key) {
                new.push(Waiting {
                    key: key.to_owned(),
                    request: request.clone(),
                });
            }
        }
        for waiting in new {
            if let Some(waiting) = judge_heard(&mut so_far, waiting).map_err(|what| broken(name, what))? {
                so_far.waiting.push(waiting);
            }
        }
        Ok(())
    }
    /// The logs once more, and each actor a caller asked of as the bucket's files rebuild it at the end, so a request
    /// whose effect no log a look read showed is judged by the commit the bucket holds.
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        let name = self.name();
        let logs = served(seen, &self.unread).map_err(|what| broken(name, what))?;
        let mut so_far = self.heard.try_borrow_mut().map_err(|_| broken(name, in_use()))?;
        let mut folds = vec![];
        for (log, app) in &logs {
            folds.push(
                self.folds
                    .of(seen, log, app, Clause::Egress12)
                    .map_err(|what| broken(name, what))?,
            );
        }
        for actor in seen.actors() {
            let Some(app) = seen.app_served(actor).filter(|app| calls_out(app)) else {
                continue;
            };
            let rows = seen
                .rebuilt(actor)
                .map_err(|why| {
                    broken(
                        name,
                        format!("{actor}: the bucket's files do not rebuild at the end: {why}"),
                    )
                })?
                .unwrap_or_default();
            let log = bucket_log(actor, &rows).map_err(|what| broken(name, what))?;
            folds.push(Rc::new(
                fold(&log, app, Clause::Egress12).map_err(|what| broken(name, what))?,
            ));
        }
        for folded in &folds {
            keep_effects(&mut so_far.effects, folded, Clause::Egress12).map_err(|what| broken(name, what))?;
        }
        for waiting in std::mem::take(&mut so_far.waiting) {
            if let Some(waiting) = judge_heard(&mut so_far, waiting).map_err(|what| broken(name, what))? {
                return Err(broken(
                    name,
                    format!(
                        "the outside world heard {} {} to {:?} under key {}, which no log read by the run's end, nor \
                         the bucket, asks",
                        waiting.request.method,
                        target_of(&waiting.request),
                        waiting.request.tls_name,
                        waiting.key
                    ),
                ));
            }
        }
        for folded in &folds {
            for (key, journaled) in &folded.journaled {
                let done = journaled.queried.values().any(|done| *done);
                if done && journaled.outcome.is_none() && folded.effect(key).is_some() {
                    return Err(broken(
                        name,
                        format!(
                            "effect {key}'s status query was journaled done, and by the run's end no outcome of it is"
                        ),
                    ));
                }
            }
        }
        self.unread.none_left().map_err(|what| broken(name, what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(so_far) = self.heard.try_borrow() else {
            return vec![];
        };
        let Counts {
            effects,
            attempts,
            queries,
            ..
        } = so_far.counts;
        vec![
            ("effects' labels and journals", len_of(effects)),
            (
                "attempts and status queries the outside world heard",
                len_of(attempts.saturating_add(queries)),
            ),
        ]
    }
}

/// One request the outside world heard under an effect's key, held to S-DOOR-12 once its effect is known: an effect
/// heard attempted twice at a destination that honours no keys carries the "may repeat" label, and no status query is
/// heard of an effect at a destination that declares at most once. One whose effect no log shows yet comes back, to be
/// judged at a later look; one that is neither its effect's attempt nor its query is S-WORK-07's to name.
fn judge_heard(so_far: &mut HeardSoFar, waiting: Waiting) -> Result<Option<Waiting>, String> {
    let Some(effect) = so_far.effects.get(&waiting.key).cloned() else {
        return Ok(Some(waiting));
    };
    let Ok(attempt) = shape_of(&effect, &waiting.request) else {
        return Ok(None);
    };
    if attempt {
        let attempts = {
            let heard = so_far.attempts.entry(waiting.key.clone()).or_default();
            *heard = heard.saturating_add(1);
            *heard
        };
        so_far.counts.attempts = so_far.counts.attempts.saturating_add(1);
        if attempts > 1 && !effect.destination.honours_keys && !effect.labelled {
            return Err(format!(
                "the outside world heard {attempts} attempts of {}'s effect {} to {}, which honours no keys, and its \
                 commit at position {} stores no \"may repeat\" label on it",
                effect.actor, waiting.key, effect.to, effect.position
            ));
        }
        return Ok(None);
    }
    so_far.counts.queries = so_far.counts.queries.saturating_add(1);
    if effect.destination.at_most_once {
        return Err(format!(
            "the outside world heard a status query of {}'s effect {} to {}, which declares at most once, so its query \
             is not asked",
            effect.actor, waiting.key, effect.to
        ));
    }
    Ok(None)
}
