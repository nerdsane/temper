//! What a node says of each move one of its actors committed, once the runtime confirms that commit (S-OBSERVE-03,
//! S-DOOR-09): one typed view a move, from what the move's own transaction noted (`temper_kernel::moved::MoveTold`).
//! A move whose append failed, or whose holder was fenced before its check, noted nothing that is ever told.
//!
//! The view's words are the ones the operator's monitors read: the app, the record's type and id, the action, who it
//! ran as, the statuses it left and entered, whether it applied or what refused it, and its trace. Its trace is the request's when
//! the commit kept a traceparent, and else one of its own, drawn from the actor and the position, as its own id always
//! is, so a commit told twice is the same. It starts at the move's now and ends when the confirmation was heard.
//!
//! A step of a node's outside work, a module call's run or a call through its door, is told as a span of the trace of
//! the request behind the move that asked it, its parent that request's span, once it has ended (S-OBSERVE-04). A
//! step whose move kept no traceparent is in no request's trace and is told nothing of, so a run with no traceparent
//! says what it said before. A call carries the traceparent that names its own step, so what it reaches joins the trace.

use temper_ir::values::OpaqueId;
use temper_ir::views::{Shown, SpanId, TraceId, View};
use temper_kernel::moved::MoveTold;
use temper_kernel::status::{Missed, MissesHeard};
use temperd_execution::core::CommitTimes;

use crate::node_task::named_app;

/// What a move is called, as a view.
pub const MOVED: &str = "move";
/// What a module call's run is called, as a view.
pub const MODULE_RAN: &str = "wasm";
/// What the node's log line of a module run that did not answer is called, as a view.
pub const MODULE_FAILED: &str = "module failed";
/// What a call through the node's door is called, as a view.
pub const DOOR_CALLED: &str = "door";
/// What the node's log line of a door call that ended with no 2xx answer is called, as a view.
pub const DOOR_FAILED: &str = "door failed";
/// The stages of a move's commit, each a span inside the move's, in the order they run: its handler, a timer entry the
/// bucket had to hold first, the commit to the node's own database, and the ownership check with its files in the bucket.
pub const COMMIT_STAGES: [&str; 4] = ["handler", "timer.entry", "wal.commit", "bucket.confirm"];

/// The id of this actor's app as a route names it: its handle's name, past the `a` that marks it as an app's. It is hex,
/// which may start with a digit, so it shows as an id, not a name.
fn app_id_of(actor: &str) -> Option<OpaqueId> {
    let (_, app) = named_app(actor)?;
    app.as_str().strip_prefix('a').map(|id| OpaqueId::new(id.to_owned()))
}

/// One step of outside work in the trace of the request behind it: that trace, its parent's span (that request's, or
/// for a call a module's run makes, the run's), and its own, drawn from its actor, its work's key, which part of that
/// work it is and its attempt or place, so a step told twice is the same span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldStep {
    trace: TraceId,
    parent: SpanId,
    own: SpanId,
    app: Option<OpaqueId>,
}

impl ToldStep {
    /// The step of this actor's work under this key, this part of it at this attempt or place, if the move that asked it
    /// kept a traceparent; none if it kept none.
    #[must_use]
    pub fn of(trace_context: &[u8], named: (&str, &str, &str, u64)) -> Option<Self> {
        let (trace, parent) = TraceId::of_traceparent(trace_context)?;
        Some(Self::under(trace, parent, named))
    }

    /// A step inside this one: a call of a module's run, its parent the run's span.
    #[must_use]
    pub fn child(&self, named: (&str, &str, &str, u64)) -> Self {
        Self::under(self.trace, self.own, named)
    }

    fn under(trace: TraceId, parent: SpanId, (actor, key, part, at): (&str, &str, &str, u64)) -> Self {
        let mut named = Vec::new();
        for words in [actor, key, part] {
            named.extend_from_slice(words.as_bytes());
            named.push(0);
        }
        named.extend_from_slice(&at.to_be_bytes());
        Self {
            trace,
            parent,
            own: SpanId::drawn(&named),
            app: app_id_of(actor),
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
            ("parent_span_id", Shown::SpanId(self.parent)),
            ("start_unix_nano", Shown::Number(start)),
            ("end_unix_nano", Shown::Number(end)),
        ];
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
pub fn hear_misses(actor: &str, notes: &[Vec<u8>], mut heard: MissesHeard, mut say: impl FnMut(&str)) -> MissesHeard {
    for missed in of_kind(notes, MISSED_NOTE).filter_map(Missed::from_bytes) {
        let Missed::CheckpointSkipped { position, head_at } = missed;
        let kind = missed.word();
        if !matches!(heard.latest, Some(Missed::CheckpointSkipped { head_at: was, .. }) if was == head_at) {
            say(&format!(
                "serve: {actor} missed {kind} at position {position}: no chain head for the dedup entry at {head_at}"
            ));
        }
        heard.heard(missed);
    }
    heard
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
        let mut named = actor.as_bytes().to_vec();
        named.extend_from_slice(&told.position.to_be_bytes());
        let (trace, parent) = match TraceId::of_traceparent(&told.trace_context) {
            Some((trace, parent)) => (trace, Some(parent)),
            None => (TraceId::drawn(&named), None),
        };
        let staged = times.started_ms > 0;
        let start = told.commit_ms.saturating_mul(1_000_000);
        let end = now_ms.saturating_mul(1_000_000).max(start);
        let own = SpanId::drawn(&named);
        let mut fields = vec![("trace_id", Shown::Trace(trace)), ("span_id", Shown::SpanId(own))];
        fields.extend(parent.map(|parent| ("parent_span_id", Shown::SpanId(parent))));
        fields.extend([
            ("start_unix_nano", Shown::Number(start)),
            ("end_unix_nano", Shown::Number(end)),
            ("app_id", Shown::Id(&app)),
            // Its span's name, `<Record>.<action>` (the telemetry writer joins them).
            ("title", Shown::Name(&told.set)),
            ("name.", Shown::Name(&told.action)),
            ("entity_type", Shown::Name(&told.set)),
            ("entity_id", Shown::Id(&told.record)),
            ("temper.action", Shown::Name(&told.action)),
            ("temper.position", Shown::Number(told.position)),
            ("temper.principal", Shown::Id(&told.principal)),
        ]);
        fields.extend(told.from.as_ref().map(|from| ("temper.from_status", Shown::Name(from))));
        fields.extend(told.to.as_ref().map(|to| ("temper.to_status", Shown::Name(to))));
        fields.extend([
            ("success", Shown::Flag(told.applied())),
            ("temper.outcome", Shown::Name(&told.outcome)),
            // When the move happened, in the milliseconds the span starts at, as the Factory's collector wrote it of every
            // span, for monitors that order a record's moves.
            ("factory.transition_ms", Shown::Number(told.commit_ms)),
        ]);
        tell(&View {
            what: MOVED,
            fields: &fields,
        });
        if !staged {
            continue;
        }
        // Each stage inside the move's own span, which starts at the move's now: the handler's run began there, whatever
        // the engine read when it asked for the run.
        let edges = [
            times.started_ms.max(told.commit_ms),
            times.returned_ms,
            times.asked_ms,
            times.committed_ms,
            times.confirmed_ms,
        ];
        for (pair, what) in edges.windows(2).zip(COMMIT_STAGES) {
            let [from_ms, to_ms] = [pair.first().copied().unwrap_or(0), pair.last().copied().unwrap_or(0)];
            // A stage that never ran (a commit with no timer entry) or that has no end is not told.
            if from_ms == 0 || to_ms <= from_ms {
                continue;
            }
            let mut stage = named.clone();
            stage.extend_from_slice(what.as_bytes());
            let fields = [
                ("trace_id", Shown::Trace(trace)),
                ("span_id", Shown::SpanId(SpanId::drawn(&stage))),
                ("parent_span_id", Shown::SpanId(own)),
                ("start_unix_nano", Shown::Number(from_ms.saturating_mul(1_000_000))),
                ("end_unix_nano", Shown::Number(to_ms.saturating_mul(1_000_000))),
                ("app_id", Shown::Id(&app)),
            ];
            tell(&View { what, fields: &fields });
        }
    }
}
