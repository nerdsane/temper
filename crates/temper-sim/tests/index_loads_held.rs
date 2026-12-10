//! A pass of an app's index asks each actor the index is behind on for its rows (S-READ-04), a batch at a time, and a
//! rows ask of an actor its node does not hold loads it. An actor loaded only to answer that ask must not stay loaded
//! for the idle period once it has answered and its batch's feed is sent, and the pass must never hold more actors
//! loaded than the node's reserve for loads that only read: the rest of the node's loaded room is real traffic's. On
//! a production node (30 November, from 21:42Z) loads that only read held about 1,900 actors a minute, each for
//! `ACTOR_IDLE_PERIOD`, and the node's open files climbed toward their 65,536 limit.
//!
//! This drives a node's real outside work (`OutsideWork`, its index's passes, `catch_up` and `Pass`) over a seam of
//! its own: app `a` serves `ACTORS` idle actors, each with a file and none caught up by the index. A rows ask of an
//! actor not loaded loads it, and it answers at once, so it is idle from then on. A loaded actor stays loaded until it
//! has been idle `ACTOR_IDLE_PERIOD`, or until it is let go once it is idle. The actors loaded for one round of the
//! pass must never be more than the node's reserve for them, `READ_LOADS_AT_ONCE`.
//!
//! It is a test of the simulator's crate, not the host's, since only the node's one door names an app's scope from a
//! name (`mint_running`, `checks/48-scope`), and a harness crate's seam reads names as the simulator's does.
use core::future::{pending, poll_fn, ready};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

use temper_egress::effects::{EgressCall, EgressCalling};
use temper_host::modules::FoundApp;
use temper_host::node_task::{AskFailed, Asking, Keying, Listing, NodeSeam, OutsideWork, Running, RunsEgress, Waiting};
use temper_ir::encoding::write_u64;
use temper_ir::limits::{ACTOR_IDLE_PERIOD, Caps, Milliseconds, READ_LOADS_AT_ONCE};
use temper_ir::values::{Name, Value};
use temper_ir::views::View;
use temper_kernel::commit::index::{INDEX_ACTOR, StoredAt, behind_ask, rows_ask};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::keys::VaultKey;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::served::LoadedBundle;
use temper_wasm::Signer;

/// The app's actors, every one behind in its index.
const ACTORS: usize = 2_000;
/// Where each actor's files stand: one file, which no pass has caught up.
const AT: StoredAt = StoredAt::of(1, 1);
/// The prefix the app's control actor's name is read under, before the door reads the app's own.
const NAMED: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002-";
/// Polls of the node's outside work before a round is called stuck.
const POLLS: usize = 100_000;
/// What the node tells of a round of its index's passes.
const A_ROUND: &str = "index: a round of its passes";

/// The node's clock, the actors it holds loaded and since when, and what a round came to.
#[derive(Default)]
struct World {
    now_ms: u64,
    loaded: BTreeMap<String, u64>,
    most: usize,
    rows_asked: usize,
    rounds: u64,
}

impl World {
    /// Actors put out once idle `ACTOR_IDLE_PERIOD`: each is idle from the moment it answered.
    fn goes_on(&mut self) {
        let now = self.now_ms;
        self.loaded
            .retain(|_, since| now.saturating_sub(*since) < ACTOR_IDLE_PERIOD.value().0);
    }
}

/// A node's seam: its index answers that it is behind on every actor it is asked of and takes every feed, and each
/// actor answers its rows ask with its word that its log holds nothing new.
#[derive(Clone)]
struct Seam {
    prefix: String,
    /// Each actor's entry in an ask of which actors are behind, by its own bytes.
    entries: Arc<BTreeMap<Vec<u8>, Vec<u8>>>,
    entry_bytes: usize,
    world: Arc<Mutex<World>>,
}

impl Seam {
    fn world<R>(&self, change: impl FnOnce(&mut World) -> R) -> R {
        change(&mut self.world.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn index(&self) -> String {
        format!("{}{INDEX_ACTOR}", self.prefix)
    }

    /// The index's answer to an ask of which actors are behind: every one it names.
    fn behind(&self, body: &[u8]) -> Option<Vec<u8>> {
        let listed = body.get(9..)?;
        let mut out = vec![*body.first()?];
        let mut names = Vec::new();
        for entry in listed.chunks(self.entry_bytes.max(1)) {
            names.extend_from_slice(self.entries.get(entry)?);
        }
        write_u64(
            u64::try_from(listed.len().checked_div(self.entry_bytes)?).ok()?,
            &mut out,
        );
        out.extend_from_slice(&names);
        Some(out)
    }
}

impl NodeSeam for Seam {
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a> {
        let said = if actor == self.index() {
            if body.first() == Some(&b'B') {
                self.behind(&body).ok_or(AskFailed)
            } else {
                Ok(Vec::new())
            }
        } else if body == rows_ask() {
            self.world(|world| {
                world.goes_on();
                let now = world.now_ms;
                world.loaded.entry(actor.to_owned()).or_insert(now);
                world.most = world.most.max(world.loaded.len());
                world.rows_asked = world.rows_asked.saturating_add(1);
            });
            Ok(vec![b'X'])
        } else {
            Err(AskFailed)
        };
        Box::pin(ready(said))
    }
    fn caps(&self) -> Caps {
        Caps::Production
    }
    /// A wait ends on the node's next turn, with its time passed, so the node's work hands back its turn at each wait.
    fn after(&self, wait: Milliseconds) -> Waiting<'_> {
        let mut waited = false;
        Box::pin(poll_fn(move |cx| {
            if !waited {
                waited = true;
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            self.world(|world| {
                world.now_ms = world.now_ms.saturating_add(wait.0);
                world.goes_on();
            });
            Poll::Ready(())
        }))
    }
    fn mono_ms(&self) -> u64 {
        self.world(|world| world.now_ms)
    }
    fn now_ms(&self) -> u64 {
        self.world(|world| world.now_ms)
    }
    fn random(&self) -> u64 {
        0
    }
    fn fresh_bytes(&self, _actor: &str) -> temper_kernel::seal::KeyBytes {
        [0; 32]
    }
    fn signing(&self, _actor: &str, _destination: &Name) -> Option<(Signer, Vec<Name>)> {
        None
    }
    fn keep_loaded(&self, _actor: &str, _keep: bool) {}
    fn send(&self, _call: EgressCall) -> EgressCalling<'_> {
        Box::pin(pending())
    }
    fn run_module<'a>(
        &'a self,
        _actor: &'a str,
        _module: &'a Name,
        _input: &'a Value,
        _egress: RunsEgress,
    ) -> Running<'a> {
        Box::pin(pending())
    }
    fn load_app(&self, _found: &FoundApp) -> Option<Self> {
        None
    }
    fn running(&self, actor: &str) -> Option<RunningScope> {
        mint_running(actor).ok()
    }
    fn app_of(&self, actor: &str) -> Option<ScopeHandle<AppScope>> {
        match self.running(actor)? {
            RunningScope::Actor(actor) => Some(actor.app()),
            RunningScope::PlatformLog(_) => None,
        }
    }
    fn read_key<'a>(&'a self, _key: &'a VaultKey, _version: u64, call: EgressCall) -> Keying<'a> {
        Box::pin(ready(Some(call)))
    }
    fn found_bundle(
        &self,
        _app: &ScopeHandle<AppScope>,
        _bundle: &str,
        _store: &temper_host::BundleStore,
    ) -> Option<LoadedBundle> {
        None
    }
    fn files_for_the_index<'a>(&'a self, prefix: &'a str) -> Listing<'a> {
        let listed = (prefix == self.prefix).then(|| (0..ACTORS).map(|at| (format!("{prefix}x{at:06}"), AT)).collect());
        Box::pin(ready(listed))
    }
    fn tell(&self, view: &View<'_>) {
        if view.what == A_ROUND {
            self.world(|world| world.rounds = world.rounds.saturating_add(1));
        }
    }
}

/// The seam over the app the door reads `NAMED`'s control actor as of, with each actor's entry in an ask of which are
/// behind, as `behind_ask` writes it, beside its name as the index's answer writes it.
fn seam() -> Result<Seam, String> {
    let control = mint_running(&format!("{NAMED}{CONTROL_ACTOR}")).map_err(|error| format!("{error:?}"))?;
    let RunningScope::Actor(control) = control else {
        return Err(String::from("the control actor's name reads as no app's"));
    };
    let prefix = control.app().app_key_prefix();
    let (mut entries, mut entry_bytes) = (BTreeMap::new(), 0);
    for at in 0..ACTORS {
        let actor = format!("x{at:06}");
        let one = behind_ask(&[(actor, AT)]).map_err(|error| format!("{error:?}"))?;
        let entry = one.get(9..).ok_or("an ask with no entry")?.to_vec();
        let name = entry
            .get(..entry.len().saturating_sub(16))
            .ok_or("an entry with no name")?
            .to_vec();
        entry_bytes = entry.len();
        entries.insert(entry, name);
    }
    Ok(Seam {
        prefix,
        entries: Arc::new(entries),
        entry_bytes,
        world: Arc::new(Mutex::new(World::default())),
    })
}

#[test]
#[ignore = "index-path read loads wait for t-v2-index-read-loads-keep-placement: a LoadToRead before the rows ask would move an unplaced actor onto the index's node"]
fn a_pass_holds_no_more_actors_loaded_than_its_reserve() -> Result<(), String> {
    let seam = seam()?;
    let reserve = usize::try_from(READ_LOADS_AT_ONCE.value().0).unwrap_or(usize::MAX);
    let mut work = OutsideWork::<Seam>::new(Vec::new()).passing_over(seam.clone());
    work.serves([seam.prefix.clone()]);
    let mut cx = Context::from_waker(Waker::noop());
    let mut polls = 0_usize;
    while seam.world(|world| world.rounds) == 0 && polls < POLLS {
        work.turn(&mut cx);
        polls = polls.saturating_add(1);
    }
    let (most, rows_asked, now_ms) = seam.world(|world| (world.most, world.rows_asked, world.now_ms));
    assert!(
        rows_asked >= ACTORS,
        "nothing tested: a round asked {rows_asked} actors for their rows in {polls} polls, {now_ms} ms"
    );
    assert!(
        most <= reserve,
        "a round of the index's pass held {most} actors loaded, past its reserve of {reserve}: an actor loaded only to \
         answer its rows ask stays loaded for the idle period after its batch's feed is sent (a production node, 30 November: \
         the node's open files climbed toward their limit)"
    );
    Ok(())
}
