//! What a node's door does with a caller's request for an actor it does not hold, before anything claims it
//! (S-CLUSTER-02). First the actor's own machine, under its node's grants, says whether its app's policy lets the caller
//! do what it asks to any record of its type: if not, the caller hears the step's refusal there, with nothing listed,
//! claimed or woken, whether or not the record is there. Otherwise it lists that actor's files, read-only, once in a life
//! of its node. An actor with files loads as ever, unless its start would
//! fail whatever it is asked (DST-FINDINGS 281). On an actor with none, a
//! read, a move that is not a first move, or a first move the policy or the step refuses gets its answer here, under the
//! door its actor would ask, with no claim, activation or snapshot. A listing that failed says nothing of what is there,
//! so what a caller hears of it is a typed failure and never absent.
//!
//! That listing is `temperd_storage::names::Listing`, which does no I/O: a node asks the bucket what it says and tells it
//! what came, on an S3 bucket or on the simulator's, so what a node makes of the answer is one piece of code.

use temper_api::shell::AskEnded;
use temper_ir::values::Name;
use temper_ir::views::{Shown, View};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::scope::{ActorScope, InputError, RunningScope, ScopeHandle};
use temper_kernel::served::{FindsTables, fails_at_its_start};
use temper_kernel::{ActorMachine, MachineError, MakesMachine, NodeRow};

use crate::grants::{GrantsAsk, NodeGrants};
use crate::node_io::{DoorIo, NodeIo};
use crate::node_task::named_app;
use crate::pointers::board_key;
use crate::told::ToldStep;
use crate::{AtItsTime, Given, told_what_it_serves};

/// What the door does with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtTheDoor {
    /// It goes to the actor, which starts if it has to.
    ToTheActor,
    /// This is its reply, in the form the actor would have given it.
    Answered(Vec<u8>),
    /// The listing failed, so nothing can be said.
    ListingFailed,
    /// It does not read as anything an actor takes.
    Unreadable(MachineError),
    /// Its actor's start fails on this node whatever it is asked, so nothing claims it (DST-FINDINGS 281).
    FailsAtItsStart(MachineError),
}

/// What the door makes of this request for an actor of this scope, given what a listing of its files said: whether it
/// has any, or `None` if the listing failed. What it says of an actor with no files is that actor's own machine's to
/// say, under the bundle this node has adopted of its app's pointer, on no rows. Before it has read that pointer it has
/// nothing to say, so what is asked goes to the actor, whose start waits for the read. It is decided at this time on the
/// node's wall clock and this reading of its monotonic one, which the window of its app's grants counts on.
pub fn at_the_door<M: MakesMachine>(
    given: &Given,
    running: Result<RunningScope, InputError>,
    (has_files, on_board): (Option<bool>, impl Fn(&[u8]) -> Option<Vec<u8>>),
    request: &[u8],
    (now_ms, mono_ms): (u64, u64),
) -> AtTheDoor {
    let given = &AtItsTime(given, mono_ms);
    let held = running.as_ref().ok();
    let pointer = held.and_then(|one| on_board(&board_key(one, NodeRow::Pointer)?));
    // An actor that would claim, restore and fail again on each ask is answered here, files or none.
    if let (Some(_), Some(RunningScope::Actor(actor))) = (has_files, held)
        && let Some(why) = fails_at_its_start(given, actor, pointer.as_deref())
    {
        return AtTheDoor::FailsAtItsStart(why);
    }
    match has_files {
        None => AtTheDoor::ListingFailed,
        Some(true) => AtTheDoor::ToTheActor,
        Some(false) => {
            let told = by_its_machine::<M>(given, &running, pointer.as_deref(), |machine, held| {
                machine.told_on_nothing(held, request, now_ms)
            });
            match told {
                Ok(Some(reply)) => AtTheDoor::Answered(reply),
                Ok(None) => AtTheDoor::ToTheActor,
                Err(why) => AtTheDoor::Unreadable(why),
            }
        }
    }
}

/// What the door tells this request before it lists anything (S-CLUSTER-02): the refusal the actor's step would give a
/// caller its app's policy lets do this to no record of the actor's type, under the grants its node holds now, decided
/// by that actor's own machine under the bundle its node has adopted of its app's pointer, files or none. Anything else
/// goes on to the listing, and so does everything before the node has read that pointer, as on no files.
pub fn before_the_listing<M: MakesMachine>(
    given: &Given,
    running: &Result<RunningScope, InputError>,
    on_board: impl Fn(&[u8]) -> Option<Vec<u8>>,
    request: &[u8],
    (now_ms, mono_ms): (u64, u64),
) -> Option<Vec<u8>> {
    let given = &AtItsTime(given, mono_ms);
    let held = running.as_ref().ok();
    let pointer = held.and_then(|one| on_board(&board_key(one, NodeRow::Pointer)?));
    let told = by_its_machine::<M>(given, running, pointer.as_deref(), |machine, held| {
        machine.refused_before_it_wakes(held, request, now_ms)
    });
    told.ok().flatten()
}

/// What this request's actor's machine, made as the door makes one, under the bundle its node has adopted of its app's
/// pointer and with no rows, says of it: nothing, and it goes to the actor, before the node has read that pointer, as an
/// actor's start waits for that read. A control actor says what its own log says, so it waits for no read of it.
fn by_its_machine<M: MakesMachine>(
    given: &AtItsTime<'_>,
    running: &Result<RunningScope, InputError>,
    pointer: Option<&[u8]>,
    tell: impl FnOnce(&mut M::Machine, Option<&RunningScope>) -> Result<Option<Vec<u8>>, MachineError>,
) -> Result<Option<Vec<u8>>, MachineError> {
    let held = running.as_ref().ok();
    let waits = |actor: &ScopeHandle<ActorScope>| {
        actor.scope().actor().as_str() != CONTROL_ACTOR && given.follows(&actor.app())
    };
    if matches!(held, Some(RunningScope::Actor(actor)) if waits(actor)) && pointer.is_none() {
        return Ok(None);
    }
    let mut machine = M::machine();
    machine.runs_in(running.clone())?;
    told_what_it_serves(&mut machine, given, running);
    let doors = crate::CachedDoors(given.0);
    machine.follow_the_pointer(pointer, given, &doors, held)?;
    if let Ok(running) = running {
        machine.answers_through(&doors, running);
    }
    tell(&mut machine, held)
}

/// One caller's ask of an actor through this node's door, as a node's shell asks it, the one `temper-serve` and the
/// simulator both run: an actor of an app this node found as it ran has that app's grants asked first, if this life's
/// following says to (S-POLICY-04); then [`before_the_listing`] may refuse it, with nothing listed or woken, and its ask
/// tells no wake; then the bucket's listing of the actor's files, unless this life of the node has seen one of them
/// already, and [`at_the_door`] say what comes of it. On an actor with no files, what leaves nothing gets its answer with no claim, and a listing that failed is no
/// answer, so nothing is said to be absent (S-CLUSTER-02). The clocks it decides by are read once, before the grants'
/// ask. `running` is what the door (`mint_running`) made of the actor's name, which the caller mints where the scope
/// rules let it. An ask in a request's trace (`request`) is told as a step of that request once it ends, with the door's
/// stages and its actor's wake inside it.
pub async fn ask_at_the_door<M: MakesMachine, N: DoorIo>(
    io: &N,
    (given, grants): (&Given, &NodeGrants),
    (actor, running): (&str, Result<RunningScope, InputError>),
    (body, request): (&[u8], Option<&ToldStep>),
) -> AskEnded {
    let now_ms = io.now_ms();
    let step = request.map(|request| request.asking((actor, body), now_ms));
    let stage = |what, from_ms| {
        if let Some(step) = &step {
            step.tell_inside(what, (from_ms, io.now_ms()), |view| io.tell(view));
        }
    };
    if let Ok(running) = &running
        && let Some(ask) = grants.before_asking(running, now_ms)
    {
        adopt_grants(io, grants, &ask).await;
        stage("door.policy", now_ms);
    }
    let on_board = |key: &[u8]| io.board_get(key);
    if let Some(refused) = before_the_listing::<M>(given, &running, on_board, body, (now_ms, io.mono_ms())) {
        if let Some(step) = &step {
            step.tell_the_ask(body, (now_ms, io.now_ms()), None, |view| io.tell(view));
        }
        return AskEnded::Replied(refused);
    }
    let listed = if io.knows_files(actor) {
        Some(true)
    } else {
        let listing_ms = io.now_ms();
        let listed = io.has_files(actor).await;
        stage("door.listing", listing_ms);
        listed
    };
    let named = scope_names(&running);
    let ended = match at_the_door::<M>(given, running, (listed, on_board), body, (now_ms, io.mono_ms())) {
        AtTheDoor::ToTheActor => io.hand_on(actor, body.to_vec()).await,
        AtTheDoor::Answered(reply) => AskEnded::Replied(reply),
        AtTheDoor::ListingFailed => {
            tell_of(io, "door: a listing of an actor's files failed", &named);
            AskEnded::NeverRan
        }
        AtTheDoor::FailsAtItsStart(_) => {
            tell_of(
                io,
                "door: an actor's start fails on this node's bundle, so its door answered",
                &named,
            );
            AskEnded::HandlerFailed
        }
        AtTheDoor::Unreadable(_) => {
            tell_of(io, "door: what an actor was asked reads as nothing it takes", &named);
            AskEnded::HandlerFailed
        }
    };
    if let Some(step) = &step {
        let at = (now_ms, io.now_ms());
        step.tell_the_ask(body, at, io.woke(actor, at), |view| io.tell(view));
    }
    ended
}

/// Tells the node's telemetry this of the actor, as a view: the tenant and app its scope names, and no text of the ask
/// (S-DOOR-09).
fn tell_of<N: NodeIo>(io: &N, what: &'static str, (tenant, app): &(Option<Name>, Option<Name>)) {
    let fields: Vec<_> = tenant
        .iter()
        .map(|tenant| ("tenant", Shown::Name(tenant)))
        .chain(app.iter().map(|app| ("app", Shown::Name(app))))
        .collect();
    io.tell(&View { what, fields: &fields });
}

/// The tenant and app the door made of an actor's name, each a name as a view shows it: an app's actor names both, a
/// tenant's platform log its tenant alone, and the cluster's log, in no tenant, neither.
fn scope_names(running: &Result<RunningScope, InputError>) -> (Option<Name>, Option<Name>) {
    match running {
        Ok(RunningScope::Actor(actor)) => {
            named_app(&actor.app().app_key_prefix()).map_or((None, None), |(tenant, app)| (Some(tenant), Some(app)))
        }
        Ok(RunningScope::PlatformLog(tenant)) => {
            let prefix = tenant.tenant_key_prefix();
            (
                prefix.split('-').next().and_then(|tenant| Name::parse(tenant).ok()),
                None,
            )
        }
        Err(_) => (None, None),
    }
}

/// What a node's shell asks before it answers a request (S-POLICY-04): each ask `NodeGrants::before_a_request` says,
/// each reply adopted.
pub async fn before_a_request<N: NodeIo>(io: &N, grants: &NodeGrants) {
    for ask in grants.before_a_request(io.now_ms()) {
        adopt_grants(io, grants, &ask).await;
    }
}

/// Asks a control actor what its log holds of its app's grants, and adopts the answer, its window counted from the ask
/// (decision 210), so the clock is read before it is sent.
pub async fn adopt_grants<N: NodeIo>(io: &N, grants: &NodeGrants, ask: &GrantsAsk) {
    let asked_ms = io.mono_ms();
    let ended = io.ask(&ask.control, ask.body.clone()).await;
    grants.heard(ask, ended.ended().reply(), asked_ms);
}
