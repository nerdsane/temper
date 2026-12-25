//! What a node says of each move one of its actors committed, once the runtime confirms that commit (S-OBSERVE-03,
//! S-DOOR-09): one typed view a move, from what the move's own transaction noted (`temper_kernel::moved::MoveTold`).
//! A move whose append failed, or whose holder was fenced before its check, noted nothing that is ever told.
//!
//! The view's words are the ones the operator's monitors read: the app, the record's type and id, the action, who it
//! ran as, the statuses it left and entered, whether it applied or what refused it, and its trace. Its trace is the request's when
//! the commit kept a traceparent, and else one of its own, drawn from the actor and the position, as its own id always
//! is, so a commit told twice is the same. It starts at the move's now and ends when the confirmation was heard.
//!
//! A step of a node's outside work, a module call's run or a call through its egress, is told as a span of the trace of
//! the request behind the move that asked it, its parent that request's span, once it has ended (S-OBSERVE-04). A
//! step whose move kept no traceparent is in no request's trace and is told nothing of, so a run with no traceparent
//! says what it said before. A call carries the traceparent that names its own step, so what it reaches joins the trace.
//!
//! A request is told as a span of its own, under the span its traceparent names, or a root of a trace drawn for it, and
//! each ask its shell makes of an actor as a span inside it, with the egress adapter's stages and a wake it waited on inside that.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use temper_ir::limits::TRIMS_SAID_EVERY;
use temper_ir::values::{Name, OpaqueId};
use temper_ir::views::{Shown, SpanId, TraceId, View};
use temper_kernel::commit::index::ListAsked;
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest, ControlTold};
use temper_kernel::moved::MoveTold;
use temper_kernel::outcome::ReadRequest;
use temper_kernel::platform::PlatformRequest;
use temper_kernel::status::{Missed, MissesHeard};
use temperd_execution::core::CommitTimes;
pub use temperd_execution::core::WakeTimes;

use crate::node_task::named_app;

/// What a move is called, as a view.
pub const MOVED: &str = "move";
/// What one run of an app's control actor is called, as a view (`tell_control`).
pub const CONTROL_RAN: &str = "control.run";
/// What a module call's run is called, as a view.
pub const MODULE_RAN: &str = "wasm";
/// What the node's log line of a module run that did not answer is called, as a view.
pub const MODULE_FAILED: &str = "module failed";
/// What a call through the node's request handler is called, as a view.
pub const EGRESS_CALLED: &str = "egress";
/// What the node's log line of an egress call that ended with no 2xx answer is called, as a view.
pub const EGRESS_FAILED: &str = "egress failed";
/// The stages of a move's commit, each a span inside the move's, in the order they run: its handler, a timer entry the
/// bucket had to hold first, the commit to the node's own database, and the ownership check with its files in the bucket.
pub const COMMIT_STAGES: [&str; 4] = ["handler", "timer.entry", "wal.commit", "bucket.confirm"];
/// The stages of a wake of the actor an ask waited on, each a span inside the ask's, in the order they run: the claim of
/// its ownership, its restore with its first snapshot stored, and its start.
pub const WAKE_STAGES: [&str; 3] = ["owner.claim", "actor.restore", "actor.start"];

/// The id of this actor's app as a route names it: its handle's name, past the `a` that marks it as an app's. It is hex,
/// which may start with a digit, so it shows as an id, not a name.
fn app_id_of(actor: &str) -> Option<OpaqueId> {
    let (_, app) = named_app(actor)?;
    app.as_str().strip_prefix('a').map(|id| OpaqueId::new(id.to_owned()))
}

/// One step of outside work in the trace of the request behind it: that trace, its parent's span (that request's, or
/// for a call a module's run makes, the run's), and its own, drawn from its actor, its work's key, which part of that
/// work it is and its attempt or place, so a step told twice is the same span.
#[derive(Clone, Debug)]
pub struct ToldStep {
    trace: TraceId,
    parent: Option<SpanId>,
    own: SpanId,
    app: Option<OpaqueId>,
    /// For a request's step, the apps whose grants the request has asked at the ingress, by their key prefix: a request
    /// asks its app's grants once, before the first of its asks through the ingress, not before each
    /// (`NodeGrants::before_asking`). It is the request's own, shared by the clones of its step, so one request's asks
    /// never take another's place, as one slot every request to an app shared did.
    asked_grants: Arc<Mutex<Vec<String>>>,
}

/// The same step: what it has asked is no part of which step it is.
impl PartialEq for ToldStep {
    fn eq(&self, other: &Self) -> bool {
        (self.trace, self.parent, self.own, &self.app) == (other.trace, other.parent, other.own, &other.app)
    }
}

impl Eq for ToldStep {}

impl ToldStep {
    /// Whether this request has yet to ask the grants of the app with this key prefix at the ingress; from now on it has.
    #[must_use]
    pub fn first_grants_ask(&self, app_prefix: &str) -> bool {
        let mut asked = self.asked_grants.lock().unwrap_or_else(PoisonError::into_inner);
        if asked.iter().any(|one| one == app_prefix) {
            return false;
        }
        asked.push(app_prefix.to_owned());
        true
    }

    /// The step of this actor's work under this key, this part of it at this attempt or place, if the move that asked it
    /// kept a traceparent; none if it kept none.
    #[must_use]
    pub fn of(trace_context: &[u8], named: (&str, &str, &str, u64)) -> Option<Self> {
        let (trace, parent) = TraceId::of_traceparent(trace_context)?;
        Some(Self::under(trace, parent, named))
    }

    /// A request's own step at a node's edge: under the trace and the caller's span its one traceparent names, or the
    /// root of the trace drawn for it if it came with none, its own span drawn too.
    #[must_use]
    pub fn of_a_request(traceparent: &[u8], (drawn, own): (TraceId, SpanId)) -> Self {
        let sent = TraceId::of_traceparent(traceparent);
        let (trace, parent) = (sent.map_or(drawn, |(trace, _)| trace), sent.map(|(_, parent)| parent));
        Self::new(trace, parent, own, None)
    }

    /// This step's own span: for a request's step, the request's.
    #[must_use]
    pub const fn span(&self) -> SpanId {
        self.own
    }

    /// A step inside this one: a call of a module's run, its parent the run's span.
    #[must_use]
    pub fn child(&self, named: (&str, &str, &str, u64)) -> Self {
        Self::under(self.trace, self.own, named)
    }

    /// The step of this request's ask of this actor, asked this at this time on the node's wall clock.
    #[must_use]
    pub fn asking(&self, (actor, body): (&str, &[u8]), at_ms: u64) -> Self {
        let own = self.own.to_string().into_bytes();
        let named = [own.as_slice(), actor.as_bytes(), body, &at_ms.to_be_bytes()].concat();
        Self::new(self.trace, Some(self.own), SpanId::drawn(&named), app_id_of(actor))
    }

    /// Tells this request's span, `request`, from when it came to when it was answered, with its method and its answer's
    /// status.
    /// Its path is not told: it can hold a record's id, which a move's span tells only as that move's.
    pub fn tell_a_request(&self, at: (u64, u64), (method, status): (&str, u16), tell: impl FnOnce(&View<'_>)) {
        self.tell_request_as("request", at, (method, status), tell);
    }

    /// Tells a request that parked in a long-poll wait (`$events` or `/status?after=`) distinctly as `wait`, so
    /// intentional idle waiting is never conflated with active request latency.
    pub fn tell_a_wait(&self, at: (u64, u64), (method, status): (&str, u16), tell: impl FnOnce(&View<'_>)) {
        self.tell_request_as("wait", at, (method, status), tell);
    }

    fn tell_request_as(
        &self,
        what: &'static str,
        at: (u64, u64),
        (method, status): (&str, u16),
        tell: impl FnOnce(&View<'_>),
    ) {
        let method = OpaqueId::new(method.to_owned());
        let fields = [
            ("http.method", Shown::Id(&method)),
            ("http.status_code", Shown::Number(u64::from(status))),
            ("success", Shown::Flag(status < 500)),
        ];
        self.tell(what, at, &fields, tell);
    }

    /// Tells this stage of this step, inside it, from `start_ms` to `end_ms` on the node's wall clock: its span drawn
    /// from this step's and its name.
    pub fn tell_inside(&self, what: &'static str, at: (u64, u64), tell: impl FnOnce(&View<'_>)) {
        let own = SpanId::drawn(&[self.own.to_string().as_bytes(), what.as_bytes()].concat());
        Self::new(self.trace, Some(self.own), own, self.app.clone()).tell(what, at, &[], tell);
    }

    /// Tells each stage of this step that took at least `least_ms`, inside it: each from its edge to the next, on the
    /// node's wall clock. A stage that never ran (its edge 0) or has no end is not told.
    fn tell_stages(&self, (edges, least_ms): (&[u64], u64), stages: &[&'static str], mut tell: impl FnMut(&View<'_>)) {
        for (pair, &what) in edges.windows(2).zip(stages) {
            if let [from_ms, to_ms] = *pair
                && from_ms > 0
                && to_ms >= from_ms.saturating_add(least_ms)
            {
                self.tell_inside(what, (from_ms, to_ms), &mut tell);
            }
        }
    }

    /// Tells this ask, from when the egress adapter took it to when it ended, as a `read` named by what it reads (a record or a
    /// list) or an `actor.ask` of anything else, `asked` the kernel's word for what a platform log or a control actor was
    /// asked (never what the ask carries, S-DOOR-09), with each stage of the wake of its actor it set off inside it, however
    /// short: `woke`, its actor's latest here, which its node hands out once, to the ask it began in (`Woken::told_within`),
    /// so an ask that came to an actor already awake, or already waking, tells none of that wake (B-06).
    pub fn tell_the_ask(&self, body: &[u8], at: (u64, u64), woke: Option<WakeTimes>, mut tell: impl FnMut(&View<'_>)) {
        let read = read_of(body).and_then(|which| Name::parse(which).ok());
        let asked = asked_of(body).and_then(|word| Name::parse(word).ok());
        let named: Vec<_> = (read.iter().map(|which| ("name", Shown::Name(which))))
            .chain(asked.iter().map(|word| ("asked", Shown::Name(word))))
            .collect();
        self.tell(if read.is_some() { "read" } else { "actor.ask" }, at, &named, &mut tell);
        if let Some(woke) = woke {
            let edges = [woke.claim_ms, woke.claimed_ms, woke.restored_ms, woke.ready_ms];
            self.tell_stages((&edges, 0), &WAKE_STAGES, tell);
        }
    }

    fn under(trace: TraceId, parent: SpanId, (actor, key, part, at): (&str, &str, &str, u64)) -> Self {
        let mut named: Vec<u8> = [actor, key, part]
            .iter()
            .flat_map(|words| words.bytes().chain([0]))
            .collect();
        named.extend_from_slice(&at.to_be_bytes());
        Self::new(trace, Some(parent), SpanId::drawn(&named), app_id_of(actor))
    }

    fn new(trace: TraceId, parent: Option<SpanId>, own: SpanId, app: Option<OpaqueId>) -> Self {
        Self {
            trace,
            parent,
            own,
            app,
            asked_grants: Arc::default(),
        }
    }

    /// The traceparent a call of this step carries: its trace, with this step's span as the caller's.
    #[must_use]
    pub fn traceparent(&self) -> String {
        format!("00-{}-{}-01", self.trace, self.own)
    }

    /// Tells this step as a span named `what`, from `start_ms` to `end_ms` on the node's wall clock, with these fields.
    pub fn tell(
        &self,
        what: &'static str,
        (start_ms, end_ms): (u64, u64),
        named: &[(&'static str, Shown<'_>)],
        tell: impl FnOnce(&View<'_>),
    ) {
        let start = start_ms.saturating_mul(1_000_000);
        let end = end_ms.saturating_mul(1_000_000).max(start);
        let mut fields = vec![
            ("trace_id", Shown::Trace(self.trace)),
            ("span_id", Shown::SpanId(self.own)),
            ("start_unix_nano", Shown::Number(start)),
            ("end_unix_nano", Shown::Number(end)),
        ];
        fields.extend(self.parent.map(|parent| ("parent_span_id", Shown::SpanId(parent))));
        fields.extend(self.app.as_ref().map(|app| ("app_id", Shown::Id(app))));
        fields.extend_from_slice(named);
        tell(&View { what, fields: &fields });
    }
}

/// What a note of a move a run committed (`MoveTold`) starts with.
pub const MOVE_NOTE: &[u8] = b"m";
/// What a note of what a commit a run appended missed (`Missed`, S-CLUSTER-07) starts with.
pub const MISSED_NOTE: &[u8] = b"x";

/// A note of this kind: its byte, then its form. A note is held in memory from its run to its commit's confirmation and
/// never stored, so its byte changes no stored form.
#[must_use]
pub fn noted(kind: &[u8], form: &[u8]) -> Vec<u8> {
    [kind, form].concat()
}

/// The forms of these notes of this kind, each past its byte.
fn of_kind<'a>(notes: &'a [Vec<u8>], kind: &'static [u8]) -> impl Iterator<Item = &'a [u8]> {
    notes.iter().filter_map(move |note| note.strip_prefix(kind))
}

/// What a node has heard `actor`'s commits miss, with what these notes of one of its commits say it missed, each new one
/// said as a line of the node's log by `say`: its first, or one at another dedup entry than the latest (S-CLUSTER-07).
/// A trim that waits for a file counts for no actor: it goes into `trims` by its app, which says what it gathered at the
/// first such trim once [`TRIMS_SAID_EVERY`] has passed (t-v2-delete-starts-a-file).
pub fn hear_misses(
    actor: &str,
    notes: &[Vec<u8>],
    mut heard: MissesHeard,
    trims: &mut TrimsHeard,
    mono_ms: u64,
    mut say: impl FnMut(&str),
) -> MissesHeard {
    for missed in of_kind(notes, MISSED_NOTE).filter_map(Missed::from_bytes) {
        let kind = missed.word();
        let (position, head_at) = match missed {
            Missed::CheckpointSkipped { position, head_at } => (position, head_at),
            Missed::TrimWaited { rows, .. } => {
                if let Some(app) = app_id_of(actor).filter(|_| rows > 0) {
                    trims.heard(&app, rows, mono_ms, &mut say);
                }
                continue;
            }
        };
        if !matches!(heard.latest, Some(Missed::CheckpointSkipped { head_at: was, .. }) if was == head_at) {
            say(&format!(
                "serve: {actor} missed {kind} at position {position}: no chain head for the dedup entry at {head_at}"
            ));
        }
        heard.heard(missed);
    }
    heard
}

/// The trims of each app here that waited for a stored file since the node last said them: the rows they kept and how
/// many waited. Held in memory alone: a node that restarts starts its count again. The release with the gate says it so
/// that its rows show what the trim before it lost; release B removes it (t-v2-delete-starts-a-file).
#[derive(Debug, Default)]
pub struct TrimsHeard {
    /// When the count began, on the node's monotonic clock: its first trim since it was last said.
    since_ms: Option<u64>,
    /// Each app's rows kept and trims that waited.
    by_app: BTreeMap<String, (u64, u64)>,
}

impl TrimsHeard {
    /// One trim of `app` that kept `rows`; once [`TRIMS_SAID_EVERY`] has passed since the count began, a line for each
    /// app, and the count begins again.
    fn heard(&mut self, app: &OpaqueId, rows: u64, mono_ms: u64, say: &mut impl FnMut(&str)) {
        let since = *self.since_ms.get_or_insert(mono_ms);
        let (kept, waited) = self.by_app.entry(app.to_string()).or_default();
        *kept = kept.saturating_add(rows);
        *waited = waited.saturating_add(1);
        let gathered = mono_ms.saturating_sub(since);
        if gathered < TRIMS_SAID_EVERY.value().0 {
            return;
        }
        for (app, (kept, waited)) in core::mem::take(&mut self.by_app) {
            say(&format!(
                "serve: app {app} trim_waited: {waited} checkpoints kept {kept} log rows in {gathered} ms until a stored \
                 file held them, which the trim before the gate took out at once"
            ));
        }
        self.since_ms = None;
    }
}

/// What a read asks, by the kernel's forms: none for a move or any other ask.
fn read_of(body: &[u8]) -> Option<&'static str> {
    (ReadRequest::from_bytes(body).is_ok().then_some("record"))
        .or_else(|| ListAsked::from_bytes(body).is_ok().then_some("list"))
}

/// What a platform log was asked, by its action's word, or that a control actor was asked.
fn asked_of(body: &[u8]) -> Option<&'static str> {
    (PlatformRequest::from_bytes(body).ok().map(|asked| asked.action.word()))
        .or_else(|| ControlRequest::from_bytes(body).is_ok().then_some(CONTROL_ACTOR))
}

/// Tells each move these notes of a commit of `actor` hold, confirmed when the node's clock read `now_ms`, with a span
/// inside it for each stage of its commit that took time (`times`, from the engine; none when it has none).
pub fn tell_moves(
    actor: &str,
    notes: &[Vec<u8>],
    (times, now_ms): (CommitTimes, u64),
    mut tell: impl FnMut(&View<'_>),
) {
    let Some(app) = app_id_of(actor) else {
        return;
    };
    for told in of_kind(notes, MOVE_NOTE).filter_map(|note| MoveTold::from_bytes(note).ok()) {
        let named = [actor.as_bytes(), &told.position.to_be_bytes()].concat();
        let (trace, parent) = match TraceId::of_traceparent(&told.trace_context) {
            Some((trace, parent)) => (trace, Some(parent)),
            None => (TraceId::drawn(&named), None),
        };
        let step = ToldStep::new(trace, parent, SpanId::drawn(&named), Some(app.clone()));
        let mut fields = vec![
            // Its span's name, `<Record>.<action>` (the telemetry writer joins them).
            ("title", Shown::Name(&told.set)),
            ("name.", Shown::Name(&told.action)),
            ("entity_type", Shown::Name(&told.set)),
            ("entity_id", Shown::Id(&told.record)),
            ("temper.action", Shown::Name(&told.action)),
            ("temper.position", Shown::Number(told.position)),
            ("temper.principal", Shown::Id(&told.principal)),
        ];
        fields.extend(told.from.as_ref().map(|from| ("temper.from_status", Shown::Name(from))));
        fields.extend(told.to.as_ref().map(|to| ("temper.to_status", Shown::Name(to))));
        fields.extend([
            ("success", Shown::Flag(told.applied())),
            ("temper.outcome", Shown::Name(&told.outcome)),
            // When the move happened, in the milliseconds the span starts at, as the Factory's collector wrote it of every
            // span, for monitors that order a record's moves.
            ("factory.transition_ms", Shown::Number(told.commit_ms)),
        ]);
        // End at the runtime's own confirmation timestamp when present so node-work dequeue lag cannot inflate the
        // move's duration; clamp to commit_ms so clock skew never produces end < start.
        let end_ms = if times.confirmed_ms > 0 {
            times.confirmed_ms.max(told.commit_ms)
        } else {
            now_ms
        };
        step.tell(MOVED, (told.commit_ms, end_ms), &fields, &mut tell);
        if times.started_ms > 0 {
            // Each stage inside the move's own span, which starts at the move's now: the handler's run began there,
            // whatever the engine read when it asked for the run.
            let edges = [
                times.started_ms.max(told.commit_ms),
                times.returned_ms,
                times.asked_ms,
                times.committed_ms,
                times.confirmed_ms,
            ];
            step.tell_stages((&edges, 1), &COMMIT_STAGES, &mut tell);
        }
    }
}

/// Tells one run of an app's control actor as a typed span (`CONTROL_RAN`, S-OBSERVE-04, S-DOOR-09), recording
/// which control request ran, how many commits it decoded, the log's commit count, whether it hit the kept head,
/// and the handler duration on the node's monotonic clock.
pub fn tell_control(
    actor: &str,
    told: &ControlTold,
    (start_ms, end_ms, handler_ms, seq): (u64, u64, u64, u64),
    tell: impl FnOnce(&View<'_>),
) {
    let Ok(asked) = Name::parse(told.asked) else {
        return;
    };
    let mut named = Vec::with_capacity(actor.len().saturating_add(32));
    named.extend_from_slice(actor.as_bytes());
    named.push(0);
    named.extend_from_slice(told.asked.as_bytes());
    named.extend_from_slice(&start_ms.to_be_bytes());
    named.extend_from_slice(&seq.to_be_bytes());
    let step = ToldStep::new(TraceId::drawn(&named), None, SpanId::drawn(&named), app_id_of(actor));
    let fields = [
        ("asked", Shown::Name(&asked)),
        ("commits_decoded", Shown::Number(told.commits_decoded)),
        ("log_commits", Shown::Number(told.log_commits)),
        ("kept_hit", Shown::Flag(told.kept_hit)),
        ("handler_ms", Shown::Number(handler_ms)),
    ];
    step.tell(CONTROL_RAN, (start_ms, end_ms.max(start_ms)), &fields, tell);
}
