//! Every limit, budget and ceiling in kernel code, once each (C-04).
//!
//! A limit is one typed value per resource. Its type says its unit, and it carries its reason: what a
//! provider or a resource can hold, a named attack, or the SPEC entry whose promise sets it. Every
//! layer reads it from here, the kernel model's constants included.
//!
//! `Limit::new` is private to this file, so no other file can make one. `checks/46-limits` refuses a
//! bare number anywhere else in kernel code, a second entry for one resource and an entry whose reason
//! is none of these. An invented limit is removed, never turned into a setting.
//!
//! A number SPEC calls stated is added here, with its reason, by the unit that builds its promise. A
//! relation SPEC states between two of them is a `const _: [(); 1]` here, an array of one only if it holds, so it fails
//! the build and reaches no panic.

use crate::errors::LimitReached;
//@ use vstd::prelude::*;

//@ verus! {

/*~ verus! { ~*/

/// What a limit is counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Bytes,
    Milliseconds,
    Count,
    Levels,
}

/*~ verus! { ~*/

//@ } // verus!

/// An amount in one unit, which only a limit in that unit can be asked about.
pub trait Amount: Copy + PartialOrd {
    fn unit() -> Unit;
    fn get(self) -> u64;
    fn of(amount: u64) -> Self;
}

//@ verus! {

/// A number of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bytes(pub u64);

/// A length of time on the log holder's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Milliseconds(pub u64);

/// A number of things of the kind the limit's resource names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Count(pub u64);

/// A number of levels of nesting or recursion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Levels(pub u64);

/*~ } ~*/

//@ } // verus!

macro_rules! amount {
    ($name:ident) => {
        impl Amount for $name {
            fn unit() -> Unit {
                Unit::$name
            }
            fn get(self) -> u64 {
                self.0
            }
            fn of(amount: u64) -> Self {
                $name(amount)
            }
        }
    };
}

amount!(Bytes);
amount!(Milliseconds);
amount!(Count);
amount!(Levels);

//@ verus! {

/// Why a limit is what it is. A number with none of these reasons is an invented limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// What a provider or a resource can hold, in words.
    Resource(&'static str),
    /// The attack this limit stops, by name.
    Attack(&'static str),
    /// The SPEC entry whose promise sets this number, by ID, and what it sets.
    Spec(&'static str),
}

/// One limit: which resource, how much of it and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit<A> {
    resource: &'static str,
    value: A,
    reason: Reason,
    /// Why the small-cap profile leaves this one as it is, if it does ([`Limit::fixed`]).
    fixed: Option<&'static str>,
}

//@ } // verus!

impl<A: Amount> Limit<A> {
    /// The amount, if this limit allows it, or else the typed refusal to show.
    pub fn within(&self, amount: A) -> Result<A, LimitReached> {
        if amount > self.value {
            return Err(LimitReached {
                resource: self.resource,
                unit: A::unit(),
                limit: self.value.get(),
                amount: amount.get(),
                reason: self.reason,
            });
        }
        Ok(amount)
    }
}

/*~ } ~*/

/*~ verus! { ~*/

impl<A: Amount> Limit<A> {
    /// Only an amount has a unit, so `Limit<u64>` can't be made.
    const fn new(resource: &'static str, value: A, reason: Reason) -> Self {
        Self {
            resource,
            value,
            reason,
            fixed: None,
        }
    }
}

/*~ } ~*/

impl<A: Amount> Limit<A> {
    pub const fn resource(&self) -> &'static str {
        self.resource
    }

    pub const fn value(&self) -> A {
        self.value
    }

    pub const fn reason(&self) -> Reason {
        self.reason
    }

    /// This limit, which the small-cap profile leaves as it is, for the reason given beside it.
    #[must_use]
    pub const fn fixed(self, why: &'static str) -> Self {
        Self {
            fixed: Some(why),
            ..self
        }
    }

    /// Why the small-cap profile leaves this limit as it is, if it does.
    pub const fn why_fixed(&self) -> Option<&'static str> {
        self.fixed
    }

    /// This limit as the profile a node runs under has it (`Caps`): its own value in production, and in the small-cap
    /// profile, a size or a count divided by [`SMALL_CAPS_DIVISOR`], at least one, unless it is [`fixed`](Self::fixed).
    /// A time is no size and paces the run, and a depth bounds the stack, so neither changes.
    #[must_use]
    pub fn under(&self, caps: Caps) -> Self {
        let scales = matches!(A::unit(), Unit::Bytes | Unit::Count) && self.fixed.is_none();
        if caps == Caps::Production || !scales {
            return *self;
        }
        let divided = self.value.get().checked_div(SMALL_CAPS_DIVISOR.value.0).unwrap_or(0);
        Self {
            value: A::of(divided.max(1)),
            ..*self
        }
    }
}

/// Which values the limits take where a node reads them: production's, or the simulator's small-cap profile, in which
/// every size and count is [`SMALL_CAPS_DIVISOR`] times smaller, so a short run's workloads cross each cap a production
/// node meets only after hours (t-v2-dst-small-caps: two of Seed's faults, an index past `ACTOR_DATABASE` and feeds past
/// `ASK_BODY`, got past simulation runs that never reached either). A node is handed its profile, as it is handed its
/// bundles; serve hands every node production's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Caps {
    #[default]
    Production,
    Small,
}

/// How many times smaller the small-cap profile ([`Caps::Small`]) makes each size and count. One divisor keeps every
/// ratio between two caps, so the relations below hold under it too, and a record of tens of KB crosses a 64 KiB ask.
pub const SMALL_CAPS_DIVISOR: Limit<Count> = Limit::new(
    "the divisor of the simulator's small-cap profile",
    Count(64),
    Reason::Resource("a run crosses a 4 MiB ask at 64 KiB and a 256 MiB database at 4 MiB, within a run's steps"),
)
.fixed("it is the profile's own divisor, which divided by itself would be one");

/// How long a record id may be (S-IR-05). A role record's id may be a subject, which OpenID Connect holds to 255 bytes,
/// and a child's id is its parent's and a part, so a subject has room for a chain of parts under it.
pub const RECORD_ID: Limit<Bytes> = Limit::new(
    "a record id's length",
    Bytes(1024),
    Reason::Spec("S-IR-05: a record id fits the longest subject a role id may equal, and its children's parts"),
)
.fixed("a proof reads 1024 itself, in record_id_most, which 48-typed-ids holds to this number");

//@ verus! {

/*~ verus! { ~*/

//@ /// `RECORD_ID`, where a proof can read it.
//@ pub open spec fn record_id_most() -> nat { 1024 }

/*~
/// `RECORD_ID`, where the core's proof can read it, as the encoding's proof reads it above.
pub open spec fn record_id_most() -> nat { 1024 }
~*/

/// Does this many bytes fit `RECORD_ID`? A proof can't read a `Limit`'s value, so this says it in a form a
/// proof can read, and `checks/48-typed-ids` holds the two to one number.
pub const fn fits_a_record_id(length: usize) -> Option<usize> /*~ named fits ~*/
//@ ensures result is Some == (length <= record_id_most()),
/*~ ensures fits is Some == (length <= record_id_most()), ~*/
{
    match length {
        0x0..=0x400 => Some(length),
        _ => None,
    }
}

/*~ } ~*/

//@ } // verus!

/*~ verus! { ~*/

/// How deep kernel code may recurse on what an app gave it. A deep input once overflowed the stack and
/// took every tenant on the node with it (L2-180).
pub /*~ exec ~*/ const RECURSION: Limit<Levels> = Limit::new(
    "recursion on app input",
    Levels(128),
    Reason::Resource("a thread's default 2 MiB stack, at up to 16 KiB a level"),
);

/*~ } ~*/

/// How deep a value's one form may go as it is written or read. A list and each value in it spend a level each, so
/// what `RECURSION` lets a value nest takes twice its levels here, and a value the step can read has a form.
pub const FORM_DEPTH: Limit<Levels> = Limit::new(
    "recursion on a value's one form",
    Levels(256),
    Reason::Spec("S-IR-03: a value the step can read has its one form, at two levels to each level it nests"),
);

const _: [(); 1] = [(); if FORM_DEPTH.value().0 == RECURSION.value().0.saturating_mul(2) {
    1
} else {
    0
}];

/// How many characters a number written as text may have. Reading one costs the square of its length.
pub const DECIMAL_DIGITS: Limit<Count> = Limit::new(
    "characters of one number written as text",
    Count(4096),
    Reason::Attack("a request whose number has so many digits that reading it holds the node"),
);

/// How much one move may evaluate over values, counted in the things it touches. A small spec can ask for
/// far more than its size: a fold that doubles a list or squares an integer takes a node's memory in a few
/// dozen items.
pub const MOVE_WORK: Limit<Count> = Limit::new(
    "evaluation per move",
    Count(16_777_216),
    Reason::Attack("a spec whose fold doubles a value until the node runs out of memory"),
);

/// How deep a value in one policy request may nest. What goes deeper never reaches the evaluator, and ends
/// the move with an engine error (S-AUTH-11).
pub const POLICY_REQUEST_DEPTH: Limit<Levels> = Limit::new(
    "nesting of one policy request",
    Levels(32),
    Reason::Attack("a nested input that once aborted the process every tenant shared"),
);

/// How many values one policy request may hold. What holds more never reaches the evaluator, and ends the
/// move with an engine error (S-AUTH-11).
pub const POLICY_REQUEST_VALUES: Limit<Count> = Limit::new(
    "values in one policy request",
    Count(65_536),
    Reason::Attack("a request or a record so large that reading it for policy holds a node up"),
);

/// The most one policy evaluation may spend, whatever an app's budget says (S-AUTH-11).
pub const POLICY_WORK: Limit<Count> = Limit::new(
    "work of one policy evaluation",
    Count(16_777_216),
    Reason::Attack("a request built to hold a node in policy evaluation"),
);

/// How many tokens the Quint parser may read again, past the file's one pass, while it looks for the reading
/// Quint's own parser takes. A file of any size that people write takes far less, since a dead end sits near
/// the token that caused it. A file built so that each of its readings dies at its end takes the square of
/// its length or worse, and this bounds that (S-TENANT-06).
pub const QUINT_TOKENS_READ_AGAIN: Limit<Count> = Limit::new(
    "tokens the Quint parser reads again",
    Count(4_194_304),
    Reason::Attack("a Quint file built so that every reading of it dies at its end"),
);

/// How long what a request presents may be. It is read before its signature is checked, so what it costs to read
/// is what anyone at all can make a node spend (S-AUTH-02).
pub const PRESENTED_BYTES: Limit<Bytes> = Limit::new(
    "what a request presents as its credential",
    Bytes(16_384),
    Reason::Attack("a credential made long so that reading it costs more than refusing it should"),
);

/// How large one actor's database may grow on its node (S-LOG-10's store): a transaction that would grow it past this
/// is rolled back, and the actor then runs nothing until a wait ends. The runtime's storage holds it, counting the
/// file's pages after each statement that writes and before the commit, so a database at its cap is never taken for a
/// full disk. SQLite's own page cap is `STATEMENT_FILE_SIZE`. The count takes in free pages too, and a database
/// never shrinks, so pages freed by a trim are reused under it rather than given back (DST-FINDINGS 257, 255). A
/// database already larger when it is opened may not grow past the size it has. Each store read is given time for a
/// file this large at 4 KiB a millisecond, about 65 s.
pub const ACTOR_DATABASE: Limit<Bytes> = Limit::new(
    "one actor's database on its node",
    Bytes(268_435_456),
    Reason::Resource("a snapshot puts the whole database and a restore reads it before the actor serves, in 65 s"),
);

/// SQLite's own page cap on an actor's database: twice `ACTOR_DATABASE`. Storage counts pages only once a statement
/// has ended, so this bounds what one statement can write to the disk the node's actors share. SQLite says the same
/// when it meets this and when the disk is full, so a statement that meets this fails as a disk that refused.
pub const STATEMENT_FILE_SIZE: Limit<Bytes> = Limit::new(
    "an actor's SQLite file while a statement runs",
    Bytes(536_870_912),
    Reason::Resource("one statement can't take more of the node's shared disk than one more database at its cap"),
);

const _: [(); 1] = [(); if ACTOR_DATABASE.value().0.saturating_mul(2) == STATEMENT_FILE_SIZE.value().0 {
    1
} else {
    0
}];

/// How long a request's body may be. It is read whole before anything else it says counts, by a listener that does not yet
/// know who sent it (S-DOOR-06).
pub const REQUEST_BODY: Limit<Bytes> = Limit::new(
    "a request's body",
    Bytes(4_194_304),
    Reason::Attack("a body sent long so that reading it holds a node's memory"),
);

/// How many proposals one request makes of a bundle whose admission ended unknown, its control actor's holder having
/// gone before its end came (S-VERIFY-01).
pub const PROPOSALS_OF_ONE_REQUEST: Limit<Count> = Limit::new(
    "proposals one request makes of its bundle",
    Count(4),
    Reason::Resource("each runs a whole admission and adds two commits to the control log"),
);

/// How many proposal keys one request has: its first proposal's, and one for each of the [`PROPOSALS_OF_ONE_REQUEST`] it
/// makes again after an admission ended unknown (temper-api's `Attempts`, spent once for each). The lookup of a request's
/// own proposal asks these keys, and the control actor's decoder takes no more (DST-FINDINGS 277).
#[must_use]
pub const fn proposal_keys_of_one_request() -> u64 {
    PROPOSALS_OF_ONE_REQUEST.value().0.saturating_add(1)
}

/// How long a node waits to ask an app's control actor for its pointer again, when asking failed.
pub const POINTER_ASK_AGAIN: Limit<Milliseconds> = Limit::new(
    "a wait to ask a control actor for its pointer again",
    Milliseconds(1_000),
    Reason::Resource("an ask that failed is likely to fail again at once"),
);

/// How long a node waits for a reply to its asking for an app's pointer, or for a record's conversion, before it asks
/// again. A late reply still counts.
pub const POINTER_ASK_LASTS: Limit<Milliseconds> = Limit::new(
    "a wait for a control actor's or an actor's reply to a node's ask, before asking again",
    Milliseconds(30_000),
    Reason::Resource("an ask out is a message held at the actor, and asking again sooner piles them up there"),
);

/// How long a node gathers, by app, the trims that waited for a stored file before it says them, at the first such trim
/// after it (t-v2-delete-starts-a-file). The release with the gate is the one moment that shows how many rows the trim
/// before it was losing; release B removes the line, and this with it.
pub const TRIMS_SAID_EVERY: Limit<Milliseconds> = Limit::new(
    "how long a node gathers the trims that waited for a stored file before it says them",
    Milliseconds(3_600_000),
    Reason::Resource("a line a trim is 10,000 to 13,000 a day on Rita's node; one an hour an app is a person's read"),
);

/// How long a node waits after a deploy with converters before it asks each actor of the app to convert, so the
/// deploy's own answer goes first.
pub const CONVERSION_PASS_AFTER: Limit<Milliseconds> = Limit::new(
    "a wait after a deploy before its background pass of conversions",
    Milliseconds(30_000),
    Reason::Spec("S-EVOLVE-03: a record no one moves converts too, after the deploy's answer"),
);

/// How long a due timer of a held app waits before it looks again whether the app is served (S-EVOLVE-15), when its
/// arming keeps nothing the serve's commit could set it again from: one a checkpoint of form 2 or before kept, or one
/// of log schema 5. Every other waits for the serve's commit, which sets it again with no look. Each look writes the
/// timer's row again and asks its node to read the pointer once, so the first look after the release fires it.
pub const HELD_LOOK_AGAIN: Limit<Milliseconds> = Limit::new(
    "a wait before a held app's due timer looks again whether the app is served",
    Milliseconds(5_000),
    Reason::Resource(
        "each look of each due timer of a held app writes a row and asks its node for the pointer, so looking sooner \
         piles those up for an app of many records, and later fires each that much later once the app is served",
    ),
);

/// How often a node takes a turn at its apps' pointers: what its handlers left on its board, and what is due.
pub const POINTER_TURN_EVERY: Limit<Milliseconds> = Limit::new(
    "a wait between a node's turns at its apps' pointers",
    Milliseconds(50),
    Reason::Resource("a turn reads the board and what is open, and a deploy waits on it"),
);

/// How many rows one page of a list may hold. A `$top` past it is refused and never cut down to it, since a caller
/// who asked for more should hear it did not get it (S-READ-03).
pub const PAGE_ROWS: Limit<Count> = Limit::new(
    "rows in one page of a list",
    Count(1_000),
    Reason::Resource("a page is one answer's work on one index actor, and it grows with the rows it returns"),
);

/// How many of a page's rows one request reads at once for their out-of-line fields (S-READ-04): read one after another,
/// a page of 70 such rows took 4.5 s.
pub const HYDRATION_READS_AT_ONCE: Limit<Count> = Limit::new(
    "reads one request has out at once for a page's out-of-line fields",
    Count(16),
    Reason::Resource("each read out holds a thread of the node's and a message at a record actor"),
);

/// How many comparisons one `$filter` may hold (S-READ-03, S-READ-04). A search of several text fields, or of every one
/// (`contains(*, 'text')`), is one comparison: a search names each field at most once, and only the record's
/// declared text fields, so its work on a row is that row's own text, which the admitted spec and the row's writes fixed,
/// read against the text it looks for, as a search of one field reads it: naming more fields cannot lengthen the walk past
/// reading the rows the page returns; the attack the bound names grows only with the filter's length.
pub const FILTER_TERMS: Limit<Count> = Limit::new(
    "comparisons in one filter of a list",
    Count(16),
    Reason::Attack("a filter written long so that its walk of an index never ends"),
);

/// Longest UTF-8 text value held directly inside a scalar index B-tree key (S-READ-04). Longer text values stay
/// out of the scalar B-tree in a small per-field overflow set so bodies and markdown never bloat B-tree keys.
pub const SCALAR_INDEX_TEXT_BYTES: Limit<Bytes> = Limit::new(
    "UTF-8 bytes of one text value held in a scalar index B-tree key",
    Bytes(256),
    Reason::Resource("keeps in-memory scalar index B-tree keys bounded even when records carry long text fields"),
)
.fixed("a byte threshold on index key size, independent of cluster scale");

/// Largest canonical encoded byte size of a single field value kept inline inside an index actor's stored copy
/// (S-READ-04, S-READ-09). Larger field values stay out-of-line in their owning record actor and are hydrated on
/// demand when a list caller selects them, preventing large text or collection fields from overflowing an index
/// actor's 256 MiB SQLite database.
pub const INDEX_INLINE_VALUE_BYTES: Limit<Bytes> = Limit::new(
    "encoded bytes of one field value kept inline in an index row",
    Bytes(4_096),
    Reason::Resource("one SQLite page is 4 KiB; keeping larger field values out-of-line bounds index database growth"),
);

/// Most out-of-line hydrated rows one page of a list may return before stopping with a continuation cursor
/// (S-READ-04). Each hydrated row is an ask of its record actor, as each actor an index's feed asks is
/// (`INDEX_FEED_ACTORS`), so one un-selected list page asks no more actors at once than one feed does.
pub const INDEX_HYDRATE_ACTORS: Limit<Count> = Limit::new(
    "hydrated record actors read for one list answer",
    Count(64),
    Reason::Resource("each actor asked is one transaction in flight on its holder, and the page is one request"),
);

/// Most index entries one page walk may inspect when answering a non-selective list or text search (S-READ-04).
/// A page that hits this walk bound stops at the last inspected entry and returns a continuation cursor rather
/// than scanning an unbounded set.
pub const INDEX_SCAN_ROWS: Limit<Count> = Limit::new(
    "index entries walked in one page of a non-selective list",
    Count(10_000),
    Reason::Resource("keeps one list request's CPU work bounded regardless of total set size"),
)
.fixed("a per-page walk cap on one index actor, independent of cluster scale");

/// How many levels one `$expand` may go down (S-READ-03, S-READ-04).
pub const EXPAND_LEVELS: Limit<Levels> = Limit::new(
    "levels of one $expand",
    Levels(2),
    Reason::Resource("each level reads a read decision for each row of the level above"),
);

/// How many items an `$expand` may ask for of one row (S-READ-03, S-READ-04).
pub const EXPAND_ITEMS: Limit<Count> = Limit::new(
    "items one $expand holds of one row",
    Count(100),
    Reason::Resource("repeated items repeat the read of each, so depth alone bounds nothing"),
);

/// How many reads one simulation makes: one of each actor its runs reach, and one of the tenant's log for each person
/// its moves name by subject (S-READ-10, S-AUTH-01).
pub const READS_ONE_SIMULATION_MAKES: Limit<Count> = Limit::new(
    "reads one simulation makes: each actor it reaches, and each person it names by subject",
    Count(64),
    Reason::Resource(
        "each actor's records are held whole in the program's memory and each one reached runs it again, and each \
         person is asked of the tenant's log before it runs",
    ),
);

/// How long one simulation program may run before the node kills it (S-READ-10, C-15).
pub const SIMULATION_RUNS_WITHIN: Limit<Milliseconds> = Limit::new(
    "the time a node lets one simulation program run",
    Milliseconds(30_000),
    Reason::Resource("a run holds one CPU of the node and its caller's connection thread until it ends"),
);

/// The steps one simulation request's runs take in all, which its `steps` divides among its seeds (S-READ-10), and the steps
/// the steady-input check takes in all, divided among its starts.
pub const STEPS_ONE_SIMULATION_RUNS: Limit<Count> = Limit::new(
    "steps one simulation request's runs take in all",
    Count(100_000),
    Reason::Resource("its runs hold one CPU of the node until they end, and a count, not the clock, stops them alike"),
);

/// How often a node looks whether a program it runs has exited.
pub const PROGRAM_EXIT_LOOKED_AT_EVERY: Limit<Milliseconds> = Limit::new(
    "time between a node's looks at whether a program it runs has exited",
    Milliseconds(5),
    Reason::Resource("each look is one system call, and its caller waits at most this past the program's end"),
);

/// How many asks one `POST /api/authorize` makes: one of each move it names, and one of the tenant's log for each person
/// its moves name by subject (S-READ-03, S-READ-02, S-AUTH-01).
pub const ASKS_ONE_AUTHORIZE_MAKES: Limit<Count> = Limit::new(
    "asks one request to authorize makes: each move it names, and each person it names by subject",
    Count(64),
    Reason::Resource(
        "each move is decided on its actor's turn and each person is asked of the tenant's log, and the request \
         answers them all before it ends",
    ),
);

/// How long a request's head may be, read before anything else it says counts (S-DOOR-06).
pub const REQUEST_HEAD: Limit<Bytes> = Limit::new(
    "a request's head",
    Bytes(65_536),
    Reason::Attack("headers sent long so that reading them holds a node's memory"),
);

/// How long a listener gives a whole request to arrive, from its first byte on (S-DOOR-06). A whole request whose node
/// is not yet ready waits for it no longer than this either, and is then told it never ran (S-CLUSTER-03).
pub const REQUEST_READ_WITHIN: Limit<Milliseconds> = Limit::new(
    "the time a listener waits for a whole request",
    Milliseconds(30_000),
    Reason::Attack("a request sent a byte at a time so that it holds its connection for good"),
);

/// How long a listener gives its answer to leave, each write of it (S-DOOR-06).
pub const REQUEST_ANSWER_WITHIN: Limit<Milliseconds> = Limit::new(
    "the time a listener waits for an answer to leave",
    Milliseconds(30_000),
    Reason::Attack("a caller that stops reading so that its answer holds its connection for good"),
);

/// How far a delivery's signed time may be from the node's clock, either way, and still be taken (S-DOOR-05's
/// freshness window): a captured delivery replayed later than this is refused, while a provider's own retries, which
/// sign each attempt afresh, are not.
pub const HOOK_FRESHNESS: Limit<Milliseconds> = Limit::new(
    "time between a hook delivery's signed time and its arrival",
    Milliseconds(300_000),
    Reason::Spec("S-DOOR-05: a signed time past five minutes is a replay, as GitHub's and Stripe's checks hold"),
);

/// How long a node's shell holds a wait on a status that nothing has moved before it reads that status again
/// (S-CLUSTER-07, S-WORK-04). A wait that nothing moves for this long is answered again with what it waited on, and the
/// caller waits again: what it costs is one read of the platform logs this often, not one each time it is asked.
pub const STATUS_WAIT_HELD: Limit<Milliseconds> = Limit::new(
    "the time a node's shell holds a status wait before reading it again",
    Milliseconds(60_000),
    Reason::Resource("a held wait holds a thread of its connection, of which a node holds only so many at once"),
);

/// How many requests a listener takes at once (S-DOOR-06). Past it a connection is closed and costs only itself.
pub const REQUESTS_AT_ONCE: Limit<Count> = Limit::new(
    "requests a listener takes at once",
    Count(1_024),
    Reason::Resource("a thread each, which a node's memory holds this many of"),
);

/// A node's file table is one budget, shared out in parts that each have a bound the code holds, so their sum fits
/// the process's soft limit of open files: a connection for each request its listener takes (`REQUESTS_AT_ONCE`), a
/// connection for each request its bucket client has out (`BUCKET_CONNECTIONS`), a connection for each outside
/// call it has open (`OUTSIDE_CONNECTIONS_AT_ONCE`), the node's own files (`NODE_OWN_FILES`), and what is left for its
/// actors' stores, at most as many actors loaded as those files hold (`temperd_execution::Config::of_a_node_holding`).
///
/// How many requests the node's bucket client has out at once: past it a request waits for one to end. Each holds a
/// connection, and the client keeps no more connections than it ever had requests out.
pub const BUCKET_CONNECTIONS: Limit<Count> = Limit::new(
    "connections a node's bucket client holds, one for each request it has out",
    Count(256),
    Reason::Resource("the bucket's connections come from the process's file table, which its actors' stores share"),
);

/// How many connections to outside destinations a node holds open at once (S-WORK-07): past it a call's attempt fails
/// before it opens a file, as one whose connection the OS could not open does, and is tried again as any failed
/// attempt is.
pub const OUTSIDE_CONNECTIONS_AT_ONCE: Limit<Count> = Limit::new(
    "connections to outside destinations a node holds open at once",
    Count(256),
    Reason::Resource("handlers' outside calls take their connections from the file table the actors' stores share"),
);

/// A listener's wait before it takes connections again, after the OS could not give it one for want of a file, memory
/// or a connection that went away before it was taken. A full file table clears as connections end and idle actors are
/// put out; the listener never ends its serve for it.
pub const ACCEPT_AGAIN_AFTER: Limit<Milliseconds> = Limit::new(
    "a listener's wait to take connections again after the OS could not give it one",
    Milliseconds(100),
    Reason::Resource("a full file table or memory clears only as connections end, so taking again at once spins"),
);

/// The most bytes of one text the end of an admission carries whole to its app's control actor
/// (`VerdictRecord::deciding`): a longer one goes as its start and the sha256 and length of the whole, so the message is
/// bounded by how it is made, whatever the verdict holds. The caller hears the whole refusal in its answer.
pub const DECIDING_TEXT: Limit<Bytes> = Limit::new(
    "bytes of one text the end of an admission carries whole to its control actor",
    Bytes(256),
    Reason::Resource("a control actor's message is bounded, and an end carries a text for each rejected rule"),
);

/// How many files a node holds open of its own, beside its actors' stores and its connections: its logs, its peers'
/// connections, its admission stores and modules, and what its libraries open. The staging node held 19 idle (21
/// November, /proc/<pid>/fd, the listener and the bucket's connections among them).
pub const NODE_OWN_FILES: Limit<Count> = Limit::new(
    "files a node holds open of its own, beside its actors' stores and its connections",
    Count(512),
    Reason::Resource("the process's file table, which its actors' stores share with these"),
);

/// How many keys one issuer's set may hold: its current key and those on their way in or out (S-AUTH-02). Every
/// verification looks in the set, and every fold of its log reads it.
pub const ISSUER_KEYS: Limit<Count> = Limit::new(
    "keys in one issuer's set",
    Count(16),
    Reason::Attack("a key set made long so that every verification, and every fold of its log, costs more"),
);

/// The most memory one module call may hold, whatever its bundle declares (S-MODULE-09).
pub const MODULE_CALL_MEMORY_CEILING: Limit<Bytes> = Limit::new(
    "bytes of memory one module call holds",
    Bytes(67_108_864),
    Reason::Attack("a module that allocates without end, until the node running it runs out of memory"),
);

/// The most instructions one module call may run, whatever its bundle declares, in the engine's deterministic units
/// (S-MODULE-09).
pub const MODULE_CALL_INSTRUCTIONS_CEILING: Limit<Count> = Limit::new(
    "instructions one module call runs",
    Count(1_000_000_000),
    Reason::Attack("a module that loops without end, holding its call's slot on a node for ever"),
);

/// The most bytes a module call's inputs may come to, encoded. Past this the call does not start, and the refusal
/// names the input that went past it (S-MODULE-04).
pub const MODULE_CALL_INPUT_CEILING: Limit<Bytes> = Limit::new(
    "encoded bytes of one module call's inputs",
    Bytes(16_777_216),
    Reason::Attack("a record or a reply so large that copying it in takes a module's memory before its first line"),
);

/// The most egress calls one run of a calling module may make, whatever its bundle declares (S-MODULE-09).
pub const MODULE_RUN_CALLS_CEILING: Limit<Count> = Limit::new(
    "egress calls one run of a calling module makes",
    Count(10_000),
    Reason::Attack("a calling module that pages for ever, each call journaled, until its actor's log fills"),
);

/// The most bytes of one egress call's reply a calling module's journal holds, and hands the module. A longer reply is handed
/// over as too large, with its status and length, and none of it is journaled (S-MODULE-11).
pub const MODULE_REPLY_JOURNALED: Limit<Bytes> = Limit::new(
    "bytes of one egress call's reply a calling module's journal holds",
    Bytes(1_048_576),
    Reason::Resource("an actor's log, which holds each reply of a run until its final outcome commits"),
);

/// The most table elements one module call may hold, which its memory limit does not count (S-MODULE-09).
pub const MODULE_CALL_TABLE_CEILING: Limit<Count> = Limit::new(
    "table elements one module call holds",
    Count(65_536),
    Reason::Attack("a module that grows its tables around its memory limit, until the node runs out of memory"),
);

/// What a component's call takes as flat values before it takes a pointer instead: the canonical ABI's own number, which
/// the glue admission generates for a module must keep to (S-MODULE-02).
pub const MODULE_FLAT_PARAMETERS: Limit<Count> = Limit::new(
    "flat values a component's call takes",
    Count(16),
    Reason::Resource("what the component model's canonical ABI passes before it passes a pointer"),
);

/// How much of what Verus or rustc said of a module goes back to its proposer in a verdict (S-MODULE-08, S-MODULE-03).
pub const MODULE_TOOL_SAID_CHARACTERS: Limit<Count> = Limit::new(
    "characters of what a module's tools said, in its verdict",
    Count(2_000),
    Reason::Attack("a module whose errors fill a verdict record, which every node reads"),
);

/// The most bytes one debug message may hold, checked before any byte is copied (S-MODULE-09).
pub const MODULE_DEBUG_MESSAGE_BYTES: Limit<Bytes> = Limit::new(
    "bytes of a single message to the debug function",
    Bytes(4_096),
    Reason::Spec("S-MODULE-09: a per-message byte cap checked before any byte is copied"),
);

/// The most bytes of debug messages one module call may leave (S-MODULE-09).
pub const MODULE_DEBUG_BYTES_PER_CALL: Limit<Bytes> = Limit::new(
    "bytes of debug messages from one call",
    Bytes(65_536),
    Reason::Spec("S-MODULE-09: per-call caps on a module's debug messages, its total bytes here"),
);

/// How many debug messages one module call may leave (S-MODULE-09).
pub const MODULE_DEBUG_MESSAGES_PER_CALL: Limit<Count> = Limit::new(
    "debug messages from one call",
    Count(256),
    Reason::Spec("S-MODULE-09: per-call caps on a module's debug messages, their count here"),
);

/// How long one module call may run on a node's clock, past which it ends failed (S-MODULE-09).
pub const MODULE_CALL_DEADLINE: Limit<Milliseconds> = Limit::new(
    "a module call's real-time deadline",
    Milliseconds(5_000),
    Reason::Attack("a loop of memory.fill, which the engine charges one instruction however many bytes it touches"),
);

/// How often a node tells its module calls that time has passed, which is as closely as a deadline is kept.
pub const MODULE_DEADLINE_TICK: Limit<Milliseconds> = Limit::new(
    "time between the ticks a module call's deadline counts",
    Milliseconds(10),
    Reason::Resource("a node's clock woken a hundred times a second, which costs nothing beside a module's own work"),
);

//@ verus! {

/*~ verus! { ~*/

/// How many more levels a recursive function may go. Every recursive function in kernel code takes one
/// and spends it, so that no input can take it past its limit (C-03). It can't be copied or kept after
/// spending it, so the only levels a recursive call can go on with are those spending it gave.
#[derive(Debug, PartialEq, Eq)]
pub struct DepthLeft {
    limit: Limit<Levels>,
    left: u64,
}

impl DepthLeft {
    //@ /// How many levels are left.
    //@ pub closed spec fn left(&self) -> nat { self.left as nat }

    /*~
    /// How many levels are left, which is what a recursive function's proof of termination decreases.
    pub closed spec fn levels(&self) -> nat {
        self.left as nat
    }
    ~*/

    /// Spends one level, and gives what is below it, or the typed refusal once no level is left.
    pub fn deeper(self) -> Result<Below, LimitReached> /*~ named spent ~*/
    //@ ensures
    //@     result matches Ok(below) ==> self.left() > 0 && below.left() == self.left() - 1,
    //@     self.left() > 0 ==> result is Ok,
    /*~
        ensures
            match spent {
                Ok(below) => self.levels() > 0 && below.levels() == self.levels() - 1,
                Err(_) => self.levels() == 0,
            },
    ~*/ {
        match self.left.checked_sub(1) {
            Some(left) => Ok(Below(Self {
                limit: self.limit,
                left,
            })),
            None => Err(LimitReached {
                resource: self.limit.resource,
                unit: Unit::Levels,
                limit: self.limit.value.0,
                amount: self.limit.value.0.saturating_add(1),
                reason: self.limit.reason,
            }),
        }
    }
}

/// The levels below one call, for as many children as it has.
#[derive(Debug, PartialEq, Eq)]
pub struct Below(DepthLeft);

impl Below {
    //@ /// How many levels each child gets.
    //@ pub closed spec fn left(&self) -> nat { self.0.left() }

    /*~
    /// How many levels each of its children has.
    pub closed spec fn levels(&self) -> nat {
        self.0.levels()
    }
    ~*/

    /// One child's levels.
    pub const fn child(&self) -> DepthLeft /*~ named one ~*/
    //@ ensures result.left() == self.left(),
    /*~
        ensures
            one.levels() == self.levels(),
    ~*/ {
        DepthLeft {
            limit: self.0.limit,
            left: self.0.left,
        }
    }
}

//@ } // verus!

impl DepthLeft {
    /// All of a limit's levels, for the outermost call.
    pub const fn of(limit: Limit<Levels>) -> Self /*~ named all ~*/
    /*~
        ensures
            all.levels() == limit.levels(),
    ~*/ {
        Self {
            limit,
            left: limit.value.0,
        }
    }

    /// All of a limit's levels, for as many outermost calls as there are.
    pub const fn whole(limit: Limit<Levels>) -> Below {
        Below(Self::of(limit))
    }
}

impl Limit<Levels> {
    /*~
    /// How many levels this limit gives.
    pub closed spec fn levels(self) -> nat {
        self.value.0 as nat
    }
    ~*/
}

/*~ } ~*/

/// How many nodes the skin may write while it lowers one spec, helpers inlined. A helper that uses its
/// argument twice doubles what it is given, so a short file could ask for more than the admission's memory
/// (S-TENANT-06).
pub const LOWERED_NODES: Limit<Count> = Limit::new(
    "nodes the skin writes lowering one spec",
    Count(16_777_216),
    Reason::Attack("a helper that doubles its argument, nested until admission runs out of memory"),
);

/// How long a destination may declare its calls take, what a host's ceiling is until an operator's lowers it.
pub const DESTINATION_DEADLINE_CEILING: Limit<Milliseconds> = Limit::new(
    "a destination's deadline",
    Milliseconds(300_000),
    Reason::Resource("how long one outside attempt may hold its slot on a node"),
);

/// How long each step of a call to the store that holds the vault may wait. What it was in the middle of runs again.
pub const VAULT_STORE_STEP: Limit<Milliseconds> = Limit::new(
    "a step of a call to the vault's store",
    Milliseconds(30_000),
    Reason::Resource("how long one call to the operator's store may hold what asked it"),
);

/// How many redirects one egress call follows. Past this, the call is refused (S-DOOR-08).
pub const REDIRECTS_A_CALL_FOLLOWS: Limit<Count> = Limit::new(
    "redirects followed per egress call",
    Count(5),
    Reason::Attack("a redirect that never ends, which would hold a call's slot on a node for ever"),
);

/// How much of one reply a call through the egress adapter reads, before it decodes any of it.
pub const MAX_EGRESS_REPLY: Limit<Bytes> = Limit::new(
    "bytes per egress reply",
    Bytes(16_777_216),
    Reason::Attack("a far side that answers without end, until the node holding its reply runs out of memory"),
);

/// How many records of a type one search holds, when its rule mentions the type.
pub const RECORDS_A_RULE_MENTIONS: Limit<Count> = Limit::new(
    "records of each type a rule mentions, in one search",
    Count(2),
    Reason::Spec("S-VERIFY-04: at least 2 records of each type a rule mentions"),
);

/// How many records of a type one search holds, when its rule compares records of that type.
pub const RECORDS_A_RULE_COMPARES: Limit<Count> = Limit::new(
    "records of a type a rule compares, in one search",
    Count(3),
    Reason::Spec("S-VERIFY-04: 3 when the rule compares records of one type"),
);

/// The most records of a type a number in a rule asks one search for. A rule that compares a count with a number takes
/// one more record than that number to break, and past this no search could reach it inside a rule's budget, so the rule
/// keeps the records it names and goes to its proof.
pub const RECORDS_A_COUNT_TAKES: Limit<Count> = Limit::new(
    "records of a type a number in a rule asks one search for",
    Count(8),
    Reason::Attack("a count compared with a number no search can reach, to have admission build that many"),
);

/// How many records of a type one search holds, when only messages connect it to what the rule names.
pub const RECORDS_MESSAGES_CONNECT: Limit<Count> = Limit::new(
    "records of a type connected by messages to what a rule names, in one search",
    Count(1),
    Reason::Spec("S-VERIFY-04: 1 record of every other type connected by messages"),
);

/// What one explored state may cost. A search that reaches this per state has run out of its budget.
pub const BYTES_PER_EXPLORED_STATE: Limit<Bytes> = Limit::new(
    "bytes per explored state",
    Bytes(12_700),
    Reason::Spec("B-04: bytes per explored state below v1's 12.7 KB"),
)
.fixed("it is a measured cost of one state, which is no ceiling a run can cross");

/// The room a search's key for one tried move starts with, so that most keys write without growing.
pub const MOVE_KEY_ROOM: Limit<Bytes> = Limit::new(
    "bytes a search's key for one tried move starts with room for",
    Bytes(96),
    Reason::Resource("an action's place, a records number, an id and an input fit; a longer key grows"),
)
.fixed("it is room a buffer starts with, which grows past it, so no ceiling");

/// The room a part of a search's state starts with as it is written, so that writing most parts grows them once at most.
pub const PART_BYTES_ROOM: Limit<Bytes> = Limit::new(
    "bytes a part of a search's state starts with room for as it is written",
    Bytes(512),
    Reason::Resource("most parts fit; what is kept is cut to fit after"),
)
.fixed("it is room a buffer starts with, which grows past it, so no ceiling");

/// How many things of one kind a search keeps of its own working before it forgets them and starts again: what it read,
/// and what a rule or the step said. Forgetting one costs only the time to work it out again, so this is only what a
/// search may hold of the machine it runs on.
pub const WORKING_A_SEARCH_KEEPS: Limit<Count> = Limit::new(
    "things of one kind a search keeps of its own working",
    Count(1_048_576),
    Reason::Resource("memory on the machine a search runs on, at some hundred bytes each"),
);

/// How many tables a search splits what the step said into, so that its threads rarely wait for each other.
pub const WORKING_SHARDS: Limit<Count> = Limit::new(
    "tables holding a search's working",
    Count(32),
    Reason::Resource("threads on the machine a search runs on, of which this is about as many"),
);

/// How many decimal digits a position of a log is written in, in its row's key: as many as a `u64` can have, so that
/// every key has one length and a store lists them in the order of their positions.
pub const POSITION_DIGITS: Limit<Count> = Limit::new(
    "decimal digits of a log's position in its row's key",
    Count(20),
    Reason::Resource("the decimal digits of the largest position a u64 holds"),
)
.fixed("it is the width of a stored key, which every node reads the same in any profile");

/// How many renamings of a state the search tries to find its one canonical form. It takes as many as
/// the types' records can be ordered in, three records in each of three types here. A rule that needs
/// more leaves the types past this unrenamed, which only costs states, and its report prints which.
pub const RENAMINGS_PER_STATE: Limit<Count> = Limit::new(
    "renamings tried per generated state",
    Count(216),
    Reason::Attack("a rule naming many record types, to make its renamings the product of their factorials"),
);

/*~ verus! { ~*/

/// How many terms a polynomial may have while the checker normalizes one. Each product of sums multiplies
/// what it holds, so without this a short proof text could ask for more terms than the machine has room.
pub /*~ exec ~*/ const POLYNOMIAL_TERMS: Limit<Count> = Limit::new(
    "terms of one polynomial in a proof step",
    Count(4096),
    Reason::Attack("a proof whose products of sums grow a polynomial exponentially"),
);

/*~ } ~*/

/*~ verus! { ~*/

/// How many nodes one term of a proof may have, written out in full. The arena shares what repeats, so a
/// few lines of `let` can name a term whose full form has more nodes than there are atoms, and a walk over
/// a term costs its full form.
pub /*~ exec ~*/ const TERM_NODES: Limit<Count> = Limit::new(
    "nodes of one term in a proof, written out in full",
    Count(1_048_576),
    Reason::Attack("a proof that shares a term with itself until walking it would never end"),
);

/*~ } ~*/

/// How much work cvc5 may spend on one question, in its own deterministic resource count and never a clock.
pub const CVC5_WORK: Limit<Count> = Limit::new(
    "cvc5 resource units per question",
    Count(2_000_000),
    Reason::Attack("a question built to keep a solver working forever, which would hold the install gate"),
);

/// What the second step of a user's app may take, on the laptop, loaded, where those apps are. Only `explorer-check
/// gate-times` reads it off the clock, to say how many went past it, and nothing decides by it, as a budget is never a time.
/// A budget's rates are a fixture's: this is what they come to on users' apps.
pub const REAL_APP_SECOND_STEP_WITHIN: Limit<Milliseconds> = Limit::new(
    "a real app's second step, on the laptop",
    Milliseconds(5_000),
    Reason::Spec("B-04: a limit in seconds set from real apps once the speed work lands (decision 109)"),
);

// B-04's budgets, calibrated once on the reference machine so that an app's stands for under six seconds at a fixture's
// rates, of which proof's stand for four. `proofs/budget/calibration.txt` holds what they were worked out from, and
// `checks/82-proof-budget` holds them to it. Raising one needs approval, given in decision 100 for those that only limit
// how long the search and the checker run, so long as the checker stays fast. An app's proof totals scale with its rules past their floor here, and a
// question that proves k rules at once gets k rules' budgets, by approval: calibration 5.

/// What one rule's proofs may cost in cvc5's own resource count.
pub const CVC5_UNITS_PER_RULE: Limit<Count> = Limit::new(
    "cvc5 resource units per rule",
    Count(112_500),
    Reason::Spec("B-04: a budget per rule, so that one hard rule can't starve the rest"),
);

/// What all of an app's proofs may cost in cvc5's own resource count, at least: an app of more rules than a rule's
/// share gets a rule's budget for each, as with each per-app total here (`ProofBudget::for_app_of` in admission).
pub const CVC5_UNITS_WHOLE_APP: Limit<Count> = Limit::new(
    "cvc5 resource units over a whole app",
    Count(450_000),
    Reason::Spec("B-04: a budget per app, which scales with its rules past this (approved, calibration 5)"),
);

/// What each start of cvc5 is charged, since its start takes time that it does not count.
pub const CVC5_UNITS_PER_START: Limit<Count> = Limit::new(
    "cvc5 resource units charged for a start",
    Count(6_000),
    Reason::Spec("B-04: an app of many small questions stays inside the time its budget stands for"),
);

/// What one rule's second opinions may cost in Z3's own resource count.
pub const Z3_UNITS_PER_RULE: Limit<Count> = Limit::new(
    "z3 resource units per rule",
    Count(125_000),
    Reason::Spec("B-04: a budget per rule, in each named solver's units"),
);

/// What all of an app's second opinions may cost in Z3's own resource count, at least.
pub const Z3_UNITS_WHOLE_APP: Limit<Count> = Limit::new(
    "z3 resource units over a whole app",
    Count(500_000),
    Reason::Spec("B-04: a budget per app, in each named solver's units"),
);

/// What each start of Z3 is charged, since its start takes time that it does not count.
pub const Z3_UNITS_PER_START: Limit<Count> = Limit::new(
    "z3 resource units charged for a start",
    Count(8_500),
    Reason::Spec("B-04: the same charge for starting the other named solver"),
);

/// How many commands of proofs the small checker may run for one rule.
pub const CHECKER_STEPS_PER_RULE: Limit<Count> = Limit::new(
    "proof-checker steps per rule",
    Count(18_750),
    Reason::Spec("B-04: proof-checker steps, per rule"),
);

/// How many commands of proofs the small checker may run for one app, at least.
pub const CHECKER_STEPS_WHOLE_APP: Limit<Count> = Limit::new(
    "proof-checker steps over a whole app",
    Count(75_000),
    Reason::Spec("B-04: proof-checker steps, per app"),
);

/// How many seeds of the simulator every bundle runs on at admission, numbered from one: the fixed seed set.
pub const SEEDS_AT_ADMISSION: Limit<Count> = Limit::new(
    "seeds a bundle runs on at admission",
    Count(8),
    Reason::Spec("S-VERIFY-10: a failing seed in a fixed simulator seed set refuses a bundle"),
);

/// How many seeds past the set admission may run, one at a time, for a bundle whose set passed but did not reach every
/// kind of fault it must, until its runs reach them (decision 202). Each must pass too.
pub const SEEDS_PAST_THE_SET: Limit<Count> = Limit::new(
    "seeds a bundle may run past the set, for a kind of fault the set did not reach",
    Count(8),
    Reason::Spec("S-VERIFY-10: a fixed seed set, which a set that misses a kind of fault extends (decision 202)"),
);

/// How many states one rule's search may explore.
pub const EXPLORED_STATES_PER_RULE: Limit<Count> = Limit::new(
    "explored states per rule",
    Count(15_000),
    Reason::Spec("B-04: explored states, per rule"),
);

/// How many states all of an app's searches may explore: a whole rule's budget for each of 48 rules, as the largest of
/// users' apps holds 47, so that no rule of one loses its search to the rules before it.
pub const EXPLORED_STATES_WHOLE_APP: Limit<Count> = Limit::new(
    "explored states over a whole app",
    Count(720_000),
    Reason::Spec("B-04: explored states, per app"),
);

/// Which calibration these budgets are, which a verdict's key names. It holds nothing back, and it is here
/// since the numbers it names are, and it moves with them.
pub const CALIBRATION_VERSION: Limit<Count> = Limit::new(
    "calibration version of these budgets",
    Count(5),
    Reason::Spec("B-04: a verdict's key names the calibration it was worked out under"),
)
.fixed("it names a version of the budgets, which is no ceiling a run can cross");

/// Which verifier this release's verdicts are made by, which a verdict's key names. It holds nothing back, and it is
/// here since C-04 lets no other kernel file hold a number past 1. It moves with what the verifier decides (decision
/// 140, S-EVOLVE-12), and moving it re-admits every app in the background.
pub const VERIFIER_VERSION: Limit<Count> = Limit::new(
    "version of the verifier",
    Count(2),
    Reason::Spec("S-EVOLVE-12: a verdict's key names the verifier it was worked out by"),
)
.fixed("it names a version of the verifier, which is no ceiling a run can cross");

/// Which proof checker this release's verdicts are made by, which a verdict's key names. It holds nothing back,
/// and it is here since C-04 lets no other kernel file hold a number past 1. It moves with what the checker
/// accepts, and `small-checker-` with this number is what the checker calls itself.
pub const PROOF_CHECKER_VERSION: Limit<Count> = Limit::new(
    "version of the proof checker",
    Count(8),
    Reason::Spec("S-EVOLVE-12: a verdict's key names the proof checker it was worked out by"),
)
.fixed("it names a version of the proof checker, which is no ceiling a run can cross");

/// How many rows the rule table had when this release's key was taken over it, which is
/// `verdict_record::PROOF_CHECKER_TABLE`'s hash. It holds nothing back either. `temper-check` doesn't build while its
/// table has another number of rows, so a rule added or taken out can't reach main with the key standing, as rules
/// did twice on 9 November, when admission refused every bundle. A row whose text alone changes keeps the count:
/// `checks/44-admission-no-modes` holds the whole table's hash to the key.
pub const PROOF_CHECKER_ROWS: Limit<Count> = Limit::new(
    "rows in the rule table of this release's proof checker",
    Count(155),
    Reason::Spec("S-EVOLVE-12: a changed rule table is a new proof checker, which a verdict's key names"),
)
.fixed("it counts the rows the proof checker has, a fact of the release and no ceiling");

/// Which version of the IR's encoding this is, which every hash over its bytes holds, and which also versions the
/// Temper library for Quint. It holds nothing back, and it is here since C-04 lets no other kernel file hold a
/// number past 1. It moves with what the encoding writes and with what that library says.
pub const IR_ENCODING_VERSION: Limit<Count> = Limit::new(
    "version of the IR encoding",
    Count(21),
    Reason::Spec("S-IR-03: a bundle's hash holds the encoding's version, which also versions the Temper library"),
)
.fixed("it names a version of the IR encoding, which is no ceiling a run can cross");

/// Which version of the IR's encoding the release before wrote, which a node still reads so a cluster upgraded in place
/// serves the apps that release installed. It names the forms `encoding::before` reads, so it moves only when that
/// reader is rewritten; the encoding holds it one less than `IR_ENCODING_VERSION` at build.
pub const IR_THE_RELEASE_BEFORE_WROTE: Limit<Count> = Limit::new(
    "IR version the release before wrote, which nodes still read",
    Count(20),
    Reason::Spec("S-EVOLVE-04: a cluster upgraded in place reads what the release before stored"),
)
.fixed("it names a version of the IR encoding, which is no ceiling a run can cross");

/// How much work Z3 may spend on a second opinion, in its own deterministic resource count.
pub const Z3_WORK: Limit<Count> = Limit::new(
    "z3 resource units per question",
    Count(5_000_000),
    Reason::Attack("a question built to keep a solver working forever, which would hold the install gate"),
);

/// What a question gets that asks to see what running out does, so that it does.
pub const RUN_OUT_WORK: Limit<Count> = Limit::new(
    "resource units of a question that asks to run out",
    Count(5),
    Reason::Resource("less than any question costs a solver, so that its budget always runs out"),
);

/// How many attempts a move that needs claims gets as its position keeps moving, before it is refused with a typed
/// retryable outcome. Each is authorized afresh and keeps the request's key and caller.
pub const MOVE_ATTEMPTS: Limit<Count> = Limit::new(
    "attempts of a move that needs claims",
    Count(5),
    Reason::Spec("S-COMMIT-04: a busy record's move ends in a 503 its caller retries, and no task runs for good"),
);

/// How long a claim waits before its holder actor asks its claiming actor whether it can still commit, and then how
/// long between asks. A task has this long to finish, and one cut short only runs again.
pub const CLAIM_CHECK_AFTER: Limit<Milliseconds> = Limit::new(
    "time from a claim to its holder asking about it",
    Milliseconds(60_000),
    Reason::Spec("S-COMMIT-04: a move's task ends well before its claim is asked about, and one cut short runs again"),
);

/// How far apart two nodes' clocks may be, the one thing a message's at most once rests on.
pub const ALLOWED_CLOCK_SKEW: Limit<Milliseconds> = Limit::new(
    "skew allowed between two nodes' clocks",
    Milliseconds(30_000),
    Reason::Spec("S-WORK-05: a sender journals unknown only twice this past its message's bound"),
);

/// How long after its signing a node's upload can still be taken by the store: each is signed to expire this long after
/// the date it names (X-Amz-Expires over X-Amz-Date), and the store refuses it past that. A node's first answer after a
/// restart waits this long and more ([`older_life_uploads_land_within_ms`]), so no upload an older life signed can land
/// after the answer (S-EVOLVE-03).
pub const UPLOAD_VALID: Limit<Milliseconds> = Limit::new(
    "time from an upload's signing to the last moment the store takes it",
    Milliseconds(60_000),
    Reason::Resource(
        "R2 and S3 refuse a presigned request past X-Amz-Date plus X-Amz-Expires, which they take from 1 s to 7 days \
         (developers.cloudflare.com/r2/api/s3/presigned-urls); a minute outlasts a request's queue at the client, \
         and a restart's first answer waits on it",
    ),
);

/// How long after the store took an upload its body can still be arriving, so that it lands then.
pub const UPLOAD_LANDS_WITHIN: Limit<Milliseconds> = Limit::new(
    "time from the store taking an upload to its landing",
    Milliseconds(120_000),
    Reason::Resource(
        "a process that died leaves its sockets to the kernel, and Linux gives up an orphaned socket's unsent bytes \
         after tcp_orphan_retries, 8 by default, about 100 s of backoff",
    ),
);

/// How long after a node's life begins it gives no deploy's answer, for any app (S-EVOLVE-03): by then every upload an
/// older life of the node signed has landed or can no longer land. The wait is counted from this life's start, which
/// comes after the older life's last signing: temper-serve holds its data directory's lock (`node.lock`) from before it
/// signs anything until its process ends, and the kernel frees it only then, so a stopped or stalled older process
/// keeps a newer one from starting. Its parts: [`UPLOAD_VALID`], the store taking a signed upload no later than that past its
/// date; [`UPLOAD_LANDS_WITHIN`], the body of one it took still arriving; and twice [`ALLOWED_CLOCK_SKEW`], since the
/// older life's signing clock and the store's may each be that far from this life's.
#[must_use]
pub const fn older_life_uploads_land_within_ms() -> u64 {
    let skew = ALLOWED_CLOCK_SKEW.value().0.saturating_mul(2);
    UPLOAD_VALID
        .value()
        .0
        .saturating_add(UPLOAD_LANDS_WITHIN.value().0)
        .saturating_add(skew)
}

/// How long after its commit a message may be sent, sent again or taken by its receiver.
pub const MESSAGE_RESEND_BOUND: Limit<Milliseconds> = Limit::new(
    "time from a message's commit to its last send",
    Milliseconds(604_800_000),
    Reason::Spec("S-WORK-05: a week outlasts an outage of its receiver, and ends well inside the 30-day dedup window"),
);
const _: [(); 1] = [(); if MESSAGE_RESEND_BOUND.value().0 > ALLOWED_CLOCK_SKEW.value().0.saturating_mul(2) {
    1
} else {
    0
}];
const _: [(); 1] = [(); if message_ends_unknown_after().0 < HISTORY_WINDOW.value().0 {
    1
} else {
    0
}];

/// How long after its commit a pending message's sender journals unknown: past the bound and twice the skew, when no
/// receiver can still decide a copy (S-WORK-05).
pub const fn message_ends_unknown_after() -> Milliseconds {
    Milliseconds(
        MESSAGE_RESEND_BOUND
            .value()
            .0
            .saturating_add(ALLOWED_CLOCK_SKEW.value().0.saturating_mul(2)),
    )
}

/// How long a sender waits for an answer before it sends a message again. A copy's answer takes a commit on each side,
/// and a message's first copy is one the host keeps trying for 20 s, so a shorter wait mostly sends copies the first
/// answer is about to end, and a week of a receiver's outage costs a send per wait.
pub const MESSAGE_COPY_WAIT: Limit<Milliseconds> = Limit::new(
    "wait between two copies of a message",
    Milliseconds(30_000),
    Reason::Resource("a commit on each side of a message, each with its bucket write and ownership check"),
);

/// How many commits an owner's read of a range returns at once (S-LOG-07).
pub const CHAIN_RANGE_COMMITS: Limit<Count> = Limit::new(
    "commits in one owner's read of a range",
    Count(150),
    Reason::Resource("a reply stays one message's size, and the next range starts where this one stops"),
);

/// How long a caller's idempotency key may be. A route refuses a longer one as past this limit, naming it
/// (S-TENANT-04), and the kernel, which a route never hands one to, takes it for no key (S-COMMIT-03).
pub const IDEMPOTENCY_KEY: Limit<Bytes> = Limit::new(
    "a caller's idempotency key",
    Bytes(255),
    Reason::Attack("a key long enough to bloat every commit and dedup entry that keeps it"),
);

/// The one window dedup and history reads share.
pub const HISTORY_WINDOW: Limit<Milliseconds> = Limit::new(
    "the window a dedup entry and a history read last",
    Milliseconds(2_592_000_000),
    Reason::Spec("S-LOG-10: the one 30-day history window, which dedup shares"),
);

/// How many buckets an actor's log keeps the dedup entries or receipts past its checkpoint in, one row each
/// (`dedup::bucket_of`): at 80,000 keys in the window, about 80 to a row, so a lookup reads one row of a few KiB and
/// never the whole index. On 4 December a record with 82,933 dedup entries made a 12.35 MB checkpoint that every move
/// decoded, 674 ms each. A row past 1,002 bytes takes an overflow page of its own besides its table page's part, so the
/// rows cost up to about a page each beyond their bytes: 4 MiB at production's count, a 64th of `ACTOR_DATABASE`. The
/// small-cap profile divides the count with the database, so that stays a 64th. At production's count, a small-cap
/// platform log taking a write every five minutes met its cap of 1,024 pages holding 1.53 MB of rows, nearly all of
/// them its 1,024 bucket rows (`checks/49-fact-log-at-its-cap`, 23 Dec).
pub const DEDUP_BUCKETS: Limit<Count> = Limit::new(
    "the dedup buckets an actor's log keeps its entries past its checkpoint in",
    Count(1024),
    Reason::Resource("a lookup reads one bucket's row, of a few KiB at 80,000 keys in the window"),
);

/// The parts of its database's cap an actor's size is told in (t-v2-storage-size-warning): its node writes a line of
/// its pages at its start if it holds one part already, and again each time its pages first pass the next, so an
/// operator sees a log grow toward its cap in 16 lines, a 16th of production's `ACTOR_DATABASE` (16 MiB) apart, before a
/// write fails at it (a tenant's log stood at 4,103 of its 65,536 pages on 23 Dec, and nothing said so).
pub const SIZE_TOLD_IN_PARTS: Limit<Count> = Limit::new(
    "the parts of its database's cap an actor's size is told in",
    Count(16),
    Reason::Resource("a line at each 16th of an actor's database names a log growing well before its cap"),
)
.fixed("its parts are of the cap, which the profile already divides");

/// The most moves one page of a record's history holds, however many its caller asks for.
pub const HISTORY_PAGE: Limit<Count> = Limit::new(
    "the moves one page of a record's history holds",
    Count(128),
    Reason::Attack("a page asked for without end, so that one read copies a whole log into one reply"),
);

/// How long the kernel waits before its first resend of an effect. Each next wait is twice the last.
pub const EFFECT_FIRST_RESEND_WAIT: Limit<Milliseconds> = Limit::new(
    "the wait before an effect's first resend",
    Milliseconds(1_000),
    Reason::Spec("S-WORK-07: an effect is resent at a stated backoff"),
);

/// The longest wait between two attempts of one effect, before its jitter.
pub const EFFECT_LONGEST_WAIT: Limit<Milliseconds> = Limit::new(
    "the longest wait between an effect's attempts",
    Milliseconds(21_600_000),
    Reason::Spec("S-WORK-07: an effect is resent at a stated backoff, so a long outage costs few attempts"),
);

/// How long after its commit an effect may begin a resend, three days, well inside the dedup window, so no resend
/// outlives v2's record of its key, and with its waits that is some 25 attempts. A first attempt is not held to it,
/// since nothing was sent before it (S-DOOR-12).
pub const EFFECT_RETRY_WINDOW: Limit<Milliseconds> = Limit::new(
    "how long after its commit an effect's resends may begin",
    Milliseconds(259_200_000),
    Reason::Spec("S-WORK-07: retries stop at a stated bound inside the dedup window, and then the effect ends unknown"),
);

const _: [(); 1] = [(); if EFFECT_RETRY_WINDOW.value().0 < HISTORY_WINDOW.value().0 {
    1
} else {
    0
}];

/// How long a holder gives its node's outside work to take the next step of a pending effect before its wake-up
/// comes due, on top of the destination's deadline where one is running. It is what a lost node's pending effect waits.
pub const EFFECT_WAKE_AFTER: Limit<Milliseconds> = Limit::new(
    "how long an effect's next step may wait before its actor wakes",
    Milliseconds(30_000),
    Reason::Spec("S-WORK-01: a machine's wake-up behind pending work lets a takeover see it with nothing else asking"),
);

/// How long the body of one ask a node sends an actor may be: the pinned runtime's messaging refuses a send whose body is
/// past its `max_message_bytes` (`temperd_messaging::Config`, vendor/temperd/crates/messaging/src/lib.rs) before it
/// leaves, as one that never ran, which its sender cannot tell from any other ask that failed. So an index's feed is
/// split to fit it, and a feed too long to send is never read as the index refusing one (S-READ-04).
pub const ASK_BODY: Limit<Bytes> = Limit::new(
    "the body of one ask a node sends an actor",
    Bytes(4_194_304),
    Reason::Resource("the pinned runtime's messaging carries no message past its max_message_bytes, 4 MiB"),
);

/// How long one part of an actor's rows may be, when its answer to its index's rows ask is longer (S-READ-04): its
/// records are fed in parts of at most this many bytes, so an actor whose records together are past [`ASK_BODY`] still
/// reaches its index. Half of [`ASK_BODY`], so a feed of one part, with the feed's framing and a pass's listed name and
/// place around it, always fits in one ask, whatever that name's length, and a part leaves room for others beside it.
pub const ROWS_PART: Limit<Bytes> = Limit::new(
    "one part of an actor's rows fed to its app's index",
    Bytes(2_097_152),
    Reason::Resource("half of an ask's 4 MiB, the rest left for a feed's framing and the names and places beside it"),
);

const _: [(); 1] = [(); if ROWS_PART.value().0.saturating_mul(2) == ASK_BODY.value().0 {
    1
} else {
    0
}];

/// How many actors one feed of an app's index asks for their rows at once and hands it together (S-READ-04), and one
/// batch of an index's pass, its asks again too. An actor a pass asks is often one no node holds, so each ask may load
/// it from the store; a request at the node's edge loads its actor before any of them (`Message::live`), so a pass's
/// batch never holds a user's read or write behind its loads (one app, 10 December: before that, a pass's batch of
/// 64 cold loads held the lane for minutes, and single reads behind it timed out as 503s).
pub const INDEX_FEED_ACTORS: Limit<Count> = Limit::new(
    "actors one feed of an index, or one batch of its pass, asks and hands at once",
    Count(64),
    Reason::Resource("each actor asked is one transaction in flight on its holder, and the feed is one request"),
);

/// How long after a node's holding of an app's index begins its first pass over the app's actors for the index begins
/// (S-READ-04): a holding that begins with a node's start reads the store for what it serves, and a pass's listing of the
/// store waits behind that.
pub const INDEX_PASS_AFTER_START: Limit<Milliseconds> = Limit::new(
    "the wait after a node takes up an app's index before its first pass",
    Milliseconds(10_000),
    Reason::Resource("a pass lists the app's files in the store, which a start's own reads should not wait behind"),
);

/// How long after a pass's listing of the store failed it lists again (S-READ-04): a pass with a page of its listing not
/// answered has no listing, since the actors it would have named are the ones the index may be behind on.
pub const INDEX_PASS_RELIST: Limit<Milliseconds> = Limit::new(
    "the wait before a pass whose listing of the store failed lists it again",
    Milliseconds(10_000),
    Reason::Resource("a store that left a page unanswered is asked again later, not into the same failure at once"),
);

/// How long after one pass over an app's actors for its index ends a node begins the next (S-READ-04): a feed lost with
/// a node that does not come back is caught up by a node that lives on within this long.
pub const INDEX_PASS_EVERY: Limit<Milliseconds> = Limit::new(
    "the wait between a node's passes over an app's actors for its index",
    Milliseconds(300_000),
    Reason::Resource("each pass lists every file the app's actors keep in the store"),
);

/// How many of an app's actors one ask of its index names, for it to say which it is behind (S-READ-04).
pub const INDEX_PASS_PAGE: Limit<Count> = Limit::new(
    "actors one ask of a pass names to its index",
    Count(1_000),
    Reason::Resource("the ask is one message to the index, which a message's cap bounds"),
);

/// How many times a checkpoint an actor's commits since its latest write before the next is one, counted both in entries
/// (what the checkpoint holds: for an app's index a copy for each record and a place for each actor) and in bytes (the
/// checkpoint's own row) (S-READ-04, S-LOG-10). A checkpoint writes the whole state again, so a move costs 1 + 1/10 rows,
/// within the index's target of at most 1.1 rows a move (t-v2-index), and since every commit takes out the log before
/// the latest checkpoint, the log holds at most about 11 checkpoints and its last commit (DST-FINDINGS 255, 299). Bytes
/// are counted since entries alone let the log run past `ACTOR_DATABASE` when the records that move are the largest
/// (an index on 27 November: a 13.4 MB checkpoint and 240 MB after it). A checkpoint larger than about
/// `ACTOR_DATABASE` / 11, 24.4 MB, is due sooner, at `CHECKPOINT_ROOM`, so its log stays inside the cap at the cost of
/// more checkpoints a move; a checkpoint near `CHECKPOINT_ROOM` itself is written on nearly every commit, and one past
/// it, whose transaction holds it and the one before, is what incremental checkpoints would answer.
pub const INDEX_CHECKPOINT_AFTER: Limit<Count> = Limit::new(
    "times a checkpoint, in entries and in bytes, that an actor's commits write before its next checkpoint",
    Count(10),
    Reason::Resource("an actor's database holds its log of about 1 + 10 checkpoints within an actor's cap"),
)
.fixed("it is a ratio between two measures of one log, which has no size to scale");

/// How many commits an actor's log holds after its latest checkpoint before the next is due, whatever their entries and
/// bytes (S-LOG-10, `checkpoint_due`). Every move folds the commits after the latest checkpoint (`LogSoFar::read`), so
/// their number is what a move costs beyond the checkpoint itself. Bounded by ratios alone, a large checkpoint let the
/// log run to ten times it: on 4 December a record's 3.1 MB checkpoint was followed by 30,633
/// commits, each move folded them all, its moves fell behind one call a second, and every ask of it answered 503.
pub const CHECKPOINT_AFTER_COMMITS: Limit<Count> = Limit::new(
    "commits an actor's log holds after its latest checkpoint before its next is due",
    Count(256),
    Reason::Resource("each move folds every commit after the latest checkpoint, so this bounds a move's cost"),
);

/// How much of an actor's database its latest checkpoint and the commits after it hold before its next checkpoint is due,
/// whatever that checkpoint's size (S-LOG-10, `checkpoint_due`): half of `ACTOR_DATABASE`. A commit that is not due one
/// goes in while they hold less, and a commit is far smaller than the other half (an index's is one feed, at most
/// `ASK_BODY`), which leaves the rest of it for SQLite's own pages. A commit that is due one takes every row before the
/// commit it follows out first, in its own transaction, and it and its checkpoint reuse their pages.
pub const CHECKPOINT_ROOM: Limit<Bytes> = Limit::new(
    "an actor's latest checkpoint and the commits after it, before its next checkpoint is due",
    Bytes(134_217_728),
    Reason::Resource("half of an actor's database leaves the other half for one commit and SQLite's pages"),
);

const _: [(); 1] = [(); if CHECKPOINT_ROOM.value().0.saturating_mul(2) == ACTOR_DATABASE.value().0 {
    1
} else {
    0
}];

/// How much of an actor's database a checkpoint already past `CHECKPOINT_ROOM` and the commits after it may hold
/// before an in-place compaction checkpoint is due (S-LOG-10, `checkpoint_due`): seven-eighths of `ACTOR_DATABASE`.
/// Because an index checkpoint deletes prior log rows inside the same transaction before writing the replacement
/// checkpoint row, SQLite reuses the freed pages in place without doubling the file size, while leaving one-eighth of
/// `ACTOR_DATABASE` as headroom for SQLite page overhead.
pub const COMPACT_WATERMARK: Limit<Bytes> = Limit::new(
    "compaction watermark for deltas after an oversized checkpoint",
    Bytes(234_881_024),
    Reason::Resource("seven-eighths of the actor database leaves one-eighth headroom for SQLite page overhead"),
);

const _: [(); 1] = [(); if CHECKPOINT_ROOM.value().0 < COMPACT_WATERMARK.value().0
    && COMPACT_WATERMARK.value().0 < ACTOR_DATABASE.value().0
{
    1
} else {
    0
}];

/// The transaction of a holder's first file in its epoch, the snapshot it stores before its first reply (S-READ-04): a
/// pass that takes an actor up takes that snapshot for where its files stand, so the next pass does not take the actor
/// for one that moved.
pub const STORE_FIRST_TXID: Limit<Count> = Limit::new(
    "the transaction of a holder's first file in its epoch",
    Count(1),
    Reason::Resource("the runtime numbers each holding's files from one, the snapshot before its first reply first"),
)
.fixed("it is the runtime's number for a holding's first file, which is no ceiling");

/// How long a node waits before it asks again what a feed or a pass of an app's index could not hand over, the first
/// time; each failure after that waits twice the wait before, up to `INDEX_PASS_EVERY` (S-READ-04, node_task's
/// `ask_again_after`). The holder is an actor or the index, and a commit heard of an actor asks it at once.
pub const INDEX_ASK_AGAIN_AFTER: Limit<Milliseconds> = Limit::new(
    "the first wait before a node asks again what its app's index did not get",
    Milliseconds(500),
    Reason::Resource("a holder that does not answer waits this long, then twice as long per failure, up to a pass"),
);

/// How many times a node's outside work asks its actor to journal what it knows, before leaving that to the next
/// holder's unknown.
pub const EFFECT_JOURNAL_ASKS: Limit<Count> = Limit::new(
    "asks to journal an attempt's end",
    Count(3),
    Reason::Resource("what a node cut off from its actor's holder spends before that attempt ends unknown"),
);

/// How long a node waits to ask an app's control actor again what its log holds of the app's grants.
pub const GRANTS_ASK_AGAIN: Limit<Milliseconds> = Limit::new(
    "a wait to ask an app's control actor again what its log holds of its grants",
    Milliseconds(10_000),
    Reason::Spec("S-POLICY-04: as long as a change may take to reach a node while no barrier brings it"),
);

/// How long after the ask of the grants a node last adopted it asks for them again when a machine of the app is asked
/// something, before their window ends: half of [`GRANTS_ASK_AGAIN`], so the ask has the other half to be answered
/// before any request the node decides would find them past their window. A node asked to decide under its app's grants
/// so asks again before their 10 s window ends, and a request it decides is not refused for a window it let run out.
pub const GRANTS_ASK_AHEAD: Limit<Milliseconds> = Limit::new(
    "a wait to ask an app's control actor again, while its machines are asked, before the grants' window ends",
    Milliseconds(5_000),
    Reason::Spec("S-POLICY-04 with S-WORK-04 (decision 177): a node asks again before the grants' 10 s window ends"),
);

/// How long a node waits to ask the cluster's log again when what it asked at boot came to nothing.
pub const BOOT_ASK_AGAIN: Limit<Milliseconds> = Limit::new(
    "a wait to ask the cluster's log again at boot",
    Milliseconds(1_000),
    Reason::Spec("S-CLUSTER-02: a first start that met a node's own recovery still records its issuer"),
);

/// How much of a request one read of its connection takes. It bounds no request, which [`REQUEST_HEAD`] and
/// [`REQUEST_BODY`] do, only what one read holds at once.
pub const A_READ_OF_A_REQUEST: Limit<Bytes> = Limit::new(
    "one read of a request's connection",
    Bytes(4_096),
    Reason::Spec("S-DOOR-06: a request arrives whole however it comes, and a read holds no more than this of it"),
);

/// How many times a timer's delivery that could not run is tried again before the host gives up on it. With the host's
/// backoff, 2 s doubling to 2 minutes, that is about six minutes of failing.
pub const TIMER_DELIVERY_RETRIES: Limit<Count> = Limit::new(
    "retries of a timer's delivery",
    Count(8),
    Reason::Spec("S-WORK-03: a passing fault ends in a later fire, and only an actor that can't run gives up"),
);

/// How many of an app's overdue fires a node has out at once, from the start of each to its confirmed commit, unless the
/// operator states another number for that app.
pub const OVERDUE_FIRES_AT_ONCE: Limit<Count> = Limit::new(
    "an app's overdue fires out at once on one node",
    Count(8),
    Reason::Spec("B-10: v1's stated cap, since 1,610 timers fired at once at boot left 861 events unwritten"),
);

/// How many of an app's overdue fires a node starts in any one second, unless the operator states another number for that
/// app. A node of three then takes a backlog as fast as the runtime's scan wakes one.
pub const OVERDUE_FIRES_A_SECOND: Limit<Count> = Limit::new(
    "an app's overdue fires started in one second on one node",
    Count(8),
    Reason::Spec("B-10: an outage's backlog goes at a stated rate, and the app's other moves stay within B-03"),
);

/// The span a stated overdue rate is counted over.
pub const OVERDUE_RATE_SPAN: Limit<Milliseconds> = Limit::new(
    "the span an overdue rate is counted over",
    Milliseconds(1_000),
    Reason::Spec("B-10: the overdue rate is stated in fires per second"),
);

/// How long past its due time a timer's fire counts as overdue. A fire this soon is one a healthy node delivered on time.
pub const OVERDUE_FROM: Limit<Milliseconds> = Limit::new(
    "how late a timer's fire is before it counts as overdue",
    Milliseconds(1_000),
    Reason::Spec("B-10: only what an outage left overdue goes at the stated rate, far inside the lateness budget"),
);

/// How many transitions apart a simulated run's kept trace digests are (`temper-scenarios --digests`): two runs of one
/// seed that part first differ within that many, and `--steps` then prints those steps one by one.
pub const TRACE_DIGEST_EVERY: Limit<Count> = Limit::new(
    "transitions between two of a run's kept trace digests",
    Count(1_024),
    Reason::Resource("a digest list someone reads: a few thousand lines for a run of millions of transitions"),
)
.fixed("it is how often a run keeps a trace digest, a cadence with no cap to cross");

/// How often the elected scanner lists what is due and wakes the actors that hold it, which is what an unloaded actor's
/// timer waits for.
pub const WAKE_SCAN_EVERY: Limit<Milliseconds> = Limit::new(
    "the time between two scans for what is due",
    Milliseconds(60_000),
    Reason::Spec("B-10: an unloaded actor's timer lateness is set with the scan period as a typed limit"),
);

/// How many commits of its log an actor's start reads at most, and how often a commit says where they begin. It is what
/// the cost of a start is built from, so it is small; a row the size of a position is all it costs a log, once in this
/// many commits.
pub const LOG_TAIL_COMMITS: Limit<Count> = Limit::new(
    "commits an actor's start reads of its log",
    Count(32),
    Reason::Spec("S-CLUSTER-06: a start reads its log since its latest snapshot and never its history"),
);

/// The stated idle period: how long an actor with no request, due timer or pending work stays loaded before its node
/// unloads it. It is the runtime's own default, five minutes, which outlasts the gap between a person's clicks, so a
/// session stays warm, and is short enough that a sleeping app holds nothing soon after its last call.
pub const ACTOR_IDLE_PERIOD: Limit<Milliseconds> = Limit::new(
    "how long an idle actor stays loaded",
    Milliseconds(300_000),
    Reason::Spec("B-07: an actor with nothing to do for the stated idle period keeps nothing in memory"),
);

// An actor with a message pending wakes for it well inside its idle period, so its node never unloads it (S-CLUSTER-06).
const _: [(); 1] = [(); if MESSAGE_COPY_WAIT.value().0 < ACTOR_IDLE_PERIOD.value().0 {
    1
} else {
    0
}];

/// How long a commit's whole id is as git writes it in SHA-1, its first object format: lower-case hex, two digits
/// for each byte of the digest. An id cut short, or a branch or a tag, can name more than one commit or move
/// (decision 190).
pub const GIT_SHA1_ID: Limit<Bytes> = Limit::new(
    "the hex id git names a commit by in SHA-1",
    Bytes(40),
    Reason::Resource("git writes a SHA-1 object id as forty hex digits, and nothing shorter names one commit for good"),
)
.fixed("it is the length git writes a commit's id in, which is no ceiling");

/// The same in SHA-256, git's other object format.
pub const GIT_SHA256_ID: Limit<Bytes> = Limit::new(
    "the hex id git names a commit by in SHA-256",
    Bytes(64),
    Reason::Resource("git writes a SHA-256 object id as sixty-four hex digits, and nothing shorter names one commit"),
)
.fixed("it is the length git writes a commit's id in, which is no ceiling");

/// Whether a text this many bytes long can be a commit's whole id, in either of git's object formats.
#[must_use]
pub const fn is_a_whole_commit_id(length: u64) -> bool {
    length == GIT_SHA1_ID.value().0 || length == GIT_SHA256_ID.value().0
}

/// The largest file a blob field's declared `BlobSizeLimit` may allow, and the default ceiling when a blob field
/// declares no tighter budget (S-READ-08, C-04). A node puts a file on the store in one PUT, and an object store takes
/// one object of at most this in a single PUT: S3 says 5 GB, read here as decimal, the smaller reading, and R2 says
/// 5 GiB less 5 MiB (5,363,466,240 bytes). Uploads and reads both stream, so no node's memory sets this.
pub const BLOB_SIZE_CEILING: Limit<Bytes> = Limit::new(
    "maximum size of one stored blob",
    Bytes(5_000_000_000),
    Reason::Resource("an object store takes at most 5 GB in one PUT (S3 5 GB, R2 5 GiB less 5 MiB)"),
);

const _: [(); 1] = [(); if BLOB_SIZE_CEILING.value().0 > REQUEST_BODY.value().0 {
    1
} else {
    0
}];

/// Maximum byte window served in one open-ended `Range: bytes=start-` `206 Partial Content` reply on `GET /$value`
/// (S-READ-08, RFC 9110 section 14.2): bounds per-request RAM and object-store bandwidth when browsers probe large
/// media files with `Range: bytes=0-`.
pub const PARTIAL_CONTENT_WINDOW: Limit<Bytes> = Limit::new(
    "open-ended partial-content window for ranged media fetches",
    Bytes(2_097_152),
    Reason::Resource("bounds RAM and store bandwidth for open-ended Range: bytes=start- media probes"),
)
.fixed("it is one bounded range chunk window, not a ceiling a caller crosses");

const _: [(); 1] =
    [(); if PARTIAL_CONTENT_WINDOW.value().0 >= 1 && PARTIAL_CONTENT_WINDOW.value().0 <= BLOB_SIZE_CEILING.value().0 {
        1
    } else {
        0
    }];

/// How many bytes of a streamed upload one buffer holds at a time on receive and on S3 send (S-READ-08).
pub const UPLOAD_STREAM_CHUNK: Limit<Bytes> = Limit::new(
    "streaming transfer buffer per socket or store copy",
    Bytes(65_536),
    Reason::Resource("each upload streams one 64 KiB buffer at a time so concurrent uploads hold bounded memory"),
)
.fixed("it is one streaming buffer size, not a ceiling a caller crosses");

/// The fewest bytes a streamed file upload must deliver in each `REQUEST_READ_WITHIN` it runs (S-DOOR-06, S-READ-08):
/// a progress rule, not a deadline, so an upload over a slow link takes as long as its size needs. It stops a sender
/// that trickles a few bytes inside each read's wait to hold a listener connection for good, which a wait on each
/// read alone lets through. One streaming buffer each 30 s is about 17 kbit/s, under the slowest mobile data link
/// still carrying uploads, so a working link never falls under it and a trickler must send a whole buffer a window.
pub const UPLOAD_LEAST_PROGRESS: Limit<Bytes> = Limit::new(
    "the fewest bytes a streamed upload delivers each read window",
    Bytes(65_536),
    Reason::Attack("an upload that trickles a few bytes each read window to hold a listener connection for good"),
)
.fixed("it is a floor on progress, not a ceiling a caller crosses");

/// Default lifetime of a single-file upload grant minted by `POST /$value` (S-READ-08): five minutes to begin the
/// `PUT /$value` request (once accepted at the head, streaming is governed by `UPLOAD_LEAST_PROGRESS`).
pub const UPLOAD_GRANT_DEFAULT_WINDOW: Limit<Milliseconds> = Limit::new(
    "default window to start an upload without asking a custom expiry",
    Milliseconds(300_000),
    Reason::Spec("S-READ-08: an upload credential is scoped to one id with a short expiry before the PUT begins"),
);

/// Maximum lifetime a caller may ask for a single-file upload grant minted by `POST /$value` (S-READ-08): fifteen
/// minutes bounds exposure if a single-file upload URL or credential is leaked to a browser or external uploader.
pub const UPLOAD_GRANT_EXPIRY_LIMIT: Limit<Milliseconds> = Limit::new(
    "longest caller-requested lifetime of a single-file upload credential",
    Milliseconds(900_000),
    Reason::Attack("a leaked single-file upload bearer credential handed to a browser must expire promptly"),
);

/// How long a browser may cache an `OPTIONS /$value` CORS preflight reply (`Access-Control-Max-Age`, S-DOOR-06): ten
/// minutes matches common browser preflight caps while bounding stale preflight exposure after an origin change.
pub const UPLOAD_PREFLIGHT_CACHE: Limit<Milliseconds> = Limit::new(
    "cache lifetime of an upload CORS preflight reply",
    Milliseconds(600_000),
    Reason::Spec("S-DOOR-06: bounds how long a browser caches an upload CORS preflight response"),
);
