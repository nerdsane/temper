//! What a node's request handler does with a caller's request for an actor it does not hold, before anything claims it
//! (S-CLUSTER-02): it lists that actor's files, read-only, once in a life of its node. An actor with files loads as
//! ever, unless its start would fail whatever it is asked (DST-FINDINGS 281). On an actor with none, a
//! read, a move that is not a first move, or a first move the policy or the step refuses gets its answer here, under the
//! authorizer its actor would use, with no claim, activation or snapshot. A listing that failed says nothing of what is there,
//! so what a caller hears of it is a typed failure and never absent.
//!
//! That listing is `temperd_storage::names::Listing`, which does no I/O: a node asks the bucket what it says and tells it
//! what came, on an S3 bucket or on the simulator's, so what a node makes of the answer is one piece of code.

use temper_api::shell::AskEnded;
use temper_ir::values::Name;
use temper_ir::views::{Shown, View};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::scope::{ActorScope, InputError, RunningScope, ScopeHandle};
use temper_kernel::served::{FindsTables, fails_at_its_start};
use temper_kernel::{ActorMachine, MachineError, MakesMachine, NodeRow};

use crate::grants::{GrantsAsk, NodeGrants};
use crate::node_io::{InterceptIo, NodeIo};
use crate::node_task::named_app;
use crate::pointers::{asked_at_ingress, board_key};
use crate::told::ToldStep;
use crate::{AtItsTime, Given, told_what_it_serves};

/// What the request handler does with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intercept {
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

/// What the request handler makes of this request for an actor of this scope, given what a listing of its files said: whether it
/// has any, or `None` if the listing failed. What it says of an actor with no files is that actor's own machine's to
/// say, under the bundle this node has adopted of its app's pointer, on no rows. Before it has read that pointer it has
/// nothing to say, so what is asked goes to the actor, whose start waits for the read. It is decided at this time on the
/// node's wall clock and this reading of its monotonic one, which the window of its app's grants counts on.
pub fn intercept<M: MakesMachine>(
    given: &Given,
    running: Result<RunningScope, InputError>,
    (has_files, on_board): (Option<bool>, impl Fn(&[u8]) -> Option<Vec<u8>>),
    request: &[u8],
    (now_ms, mono_ms): (u64, u64),
) -> Intercept {
    let given = &AtItsTime(given, mono_ms);
    let held = running.as_ref().ok();
    let pointer = held.and_then(|one| on_board(&board_key(one, NodeRow::Pointer)?));
    // An actor that would claim, restore and fail again on each ask is answered here, files or none.
    if let (Some(_), Some(RunningScope::Actor(actor))) = (has_files, held)
        && let Some(why) = fails_at_its_start(given, actor, pointer.as_deref())
    {
        return Intercept::FailsAtItsStart(why);
    }
    match has_files {
        None => Intercept::ListingFailed,
        Some(true) => Intercept::ToTheActor,
        Some(false) => {
            // A control actor says what its own log says, so it waits for no read of it.
            let waits = |actor: &ScopeHandle<ActorScope>| {
                actor.scope().actor().as_str() != CONTROL_ACTOR && given.follows(&actor.app())
            };
            if matches!(held, Some(RunningScope::Actor(actor)) if waits(actor)) && pointer.is_none() {
                return Intercept::ToTheActor;
            }
            let mut machine = M::machine();
            let told = machine.runs_in(running.clone()).and_then(|()| {
                told_what_it_serves(&mut machine, given, &running);
                let authorizers = crate::CachedAuthorizers(given.0);
                machine.follow_the_pointer(pointer.as_deref(), given, &authorizers, held)?;
                if let Ok(running) = &running {
                    machine.answers_through(&authorizers, running);
                }
                machine.told_on_nothing(held, request, now_ms)
            });
            match told {
                Ok(Some(reply)) => Intercept::Answered(reply),
                Ok(None) => Intercept::ToTheActor,
                Err(why) => Intercept::Unreadable(why),
            }
        }
    }
}

/// One caller's ask of an actor through this node's request handler, as a node's shell asks it, the one `temper-serve` and the
/// simulator both run: an actor's own app, and no other, has its grants asked first, if this life's
/// following says to (S-POLICY-04); then the bucket's listing of the actor's files, unless this life of the node has
/// seen one of them already, and [`intercept`] say what comes of it. On an actor with no files, what leaves nothing
/// gets its answer with no claim, and a listing that failed is no answer, so nothing is said to be absent
/// (S-CLUSTER-02). The clocks are read once, before the grants' ask. `running` is what the scope parser (`mint_running`) made of
/// the actor's name, which the caller mints where the scope rules let it. An ask in a request's trace (`request`) is told
/// as a step of that request once it ends, with the request handler's stages and its actor's wake inside it.
pub async fn handle_request<M: MakesMachine, N: InterceptIo>(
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
        && let Some(ask) = grants.before_asking(running, now_ms, request)
    {
        adopt_grants(io, grants, &ask, true).await;
        stage("intercept.policy", now_ms);
    }
    let listed = if io.knows_files(actor) {
        Some(true)
    } else {
        let listing_ms = io.now_ms();
        let listed = io.has_files(actor).await;
        stage("intercept.listing", listing_ms);
        listed
    };
    let named = scope_names(&running);
    let on_board = |key: &[u8]| io.board_get(key);
    let mut at = intercept::<M>(given, running.clone(), (listed, on_board), body, (now_ms, io.mono_ms()));
    // An actor with no files whose node has yet to adopt its app's pointer would be taken up only for its start to read
    // that pointer, and a take-up stores the actor's first files, whatever it is asked: so the ingress asks the app's control
    // actor for the pointer itself and looks again under it, and what it can answer then takes nothing up (one app,
    // 10 December: each node life's first reads of missing ids left actors with files, which every pass took up). The
    // reply has passed the reply check, so it is durable; the ingress moves no row the handlers read, but hands the reply to
    // the node's next turn at its pointers, which adopts it as its own (`pointer_asked`), so the ingress asks it once, not
    // on each such read. What the ingress cannot answer still goes to the actor.
    if matches!(at, Intercept::ToTheActor)
        && listed == Some(false)
        && let Some((key, pointer)) = pointer_asked(io, &running).await
    {
        let on_board = |asked: &[u8]| io.board_get(asked).or_else(|| (asked == key).then(|| pointer.clone()));
        let again = intercept::<M>(given, running, (listed, on_board), body, (now_ms, io.mono_ms()));
        if matches!(again, Intercept::Answered(_)) {
            at = again;
        }
    }
    let ended = match at {
        Intercept::ToTheActor => io.hand_on(actor, body.to_vec()).await,
        Intercept::Answered(reply) => AskEnded::Replied(reply),
        Intercept::ListingFailed => {
            tell_of(io, "intercept: a listing of an actor's files failed", &named);
            AskEnded::NeverRan
        }
        Intercept::FailsAtItsStart(_) => {
            tell_of(
                io,
                "intercept: an actor's start fails on this node's bundle, so its intercept answered",
                &named,
            );
            AskEnded::HandlerFailed
        }
        Intercept::Unreadable(_) => {
            tell_of(
                io,
                "intercept: what an actor was asked reads as nothing it takes",
                &named,
            );
            AskEnded::HandlerFailed
        }
    };
    if let Some(step) = &step {
        let at = (now_ms, io.now_ms());
        step.tell_the_ask(body, at, io.woke(actor, at), |view| io.tell(view));
    }
    ended
}

/// The board's key for this actor's app's pointer and the pointer its control actor gives when asked, if this node has
/// none on its board: none for a control actor, which reads its own log, or for a control actor that gave none. A
/// pointer it gives goes to the node's next turn at its pointers too ([`asked_at_ingress`]), for the node to adopt.
async fn pointer_asked<N: InterceptIo>(
    io: &N,
    running: &Result<RunningScope, InputError>,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let Ok(held @ RunningScope::Actor(actor)) = running else {
        return None;
    };
    let key = board_key(held, NodeRow::Pointer)?;
    if actor.scope().actor().as_str() == CONTROL_ACTOR || io.board_get(&key).is_some() {
        return None;
    }
    let prefix = actor.app().app_key_prefix();
    let control = format!("{prefix}{CONTROL_ACTOR}");
    let AskEnded::Replied(reply) = io.hand_on(&control, ControlRequest::Pointer.to_bytes().ok()?).await else {
        return None;
    };
    ControlReply::from_bytes(&reply).ok()?.pointer_named()?;
    io.tell_the_pointers(asked_at_ingress(&prefix, &reply));
    Some((key, reply))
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

/// The tenant and app the request handler made of an actor's name, each a name as a view shows it: an app's actor names both, a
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

/// Asks a control actor what its log holds of its app's grants, and adopts the answer, its window counted from the ask
/// (decision 210), so the clock is read before it is sent. A request waits on the ask its ingress makes
/// (`for_a_request`), and on none the node makes as it follows its apps.
pub async fn adopt_grants<N: NodeIo>(io: &N, grants: &NodeGrants, ask: &GrantsAsk, for_a_request: bool) {
    let asked_ms = io.mono_ms();
    let (control, body) = (&ask.control, ask.body.clone());
    let ended = if for_a_request {
        io.ask_for_a_request(control, body).await
    } else {
        io.ask(control, body).await
    };
    grants.heard(ask, ended.ended().reply(), asked_ms);
}
