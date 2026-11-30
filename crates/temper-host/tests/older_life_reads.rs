//! After a restart, a node looks at what its older life left for each app it is asked a deploy's answer of, and gives
//! that answer only once each actor the older life named is stored in this life (S-EVOLVE-03). Its turns share
//! `OLDER_LIFE_READS_PER_TURN` reads among those apps. On a production node (30 November), a restart at 16:24Z and three deploys
//! about five minutes later, Arni Ops (about 14,500 actors), Axia and Pulse: none of the three answers came. A turn
//! took its reads in the order the node keeps its apps, so one app part way through its look took them all, and an
//! app after it read nothing until that app was wholly settled. A turn there lasts its store requests' round trips,
//! longer than the 1 s between one app's looks, so no turn was left over for the apps after it.
//!
//! This drives the node's real turns (`PointerTurns`, through `FactsOf` and temperd's own rules over a node's reads)
//! over a store of its own: each request it answers costs a round trip of `ROUND_TRIP_MS`, and the next turn begins
//! `PointerTurns::every_ms()` after a turn ends, as serve's driver waits. Every actor is the older life's at first; a
//! load claims it in this life, at the next epoch, with its first snapshot stored by the end of the turn that asked
//! it. Three apps, in the order the node keeps them, are asked their deploys' answers at once: `a` with `BIG`
//! actors, then `b` and `c` with `SMALL` each.
//!
//! It holds `c` to its own size: asked beside two others, its answer comes within `APPS` times the turns it takes
//! alone, plus one turn for each app, whatever the size of the apps before it. A fair share of a turn's reads among
//! the apps looking gives exactly that; reads taken in order give `c` nothing until `a` is wholly settled.
use core::ops::Bound;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use temper_host::pointers::{FactsOf, NodeWork, PointerTurns};
use temper_kernel::control::ControlReply;
use temperd_execution::core::View;
use temperd_execution::facts::NodeReads;
use temperd_ownership::store::{Operation, Response};
use temperd_ownership::{Process, actor_prefix, owner_key};

/// A store's round trip, as a turn on a production node paid it: about 64 requests a second.
const ROUND_TRIP_MS: u64 = 16;
/// The app before, as Arni Ops held about 14,500.
const BIG: usize = 15_000;
const SMALL: usize = 100;
const APPS: u64 = 3;
/// How long a run may go before it is called stuck: a day.
const DAY_MS: u64 = 86_400_000;
/// What a page of a listing holds, as the store's.
const PAGE: usize = 1_000;
/// The life before, and this one.
const OLDER: Process = Process { node: 1, boot: 1 };
const THIS: Process = Process { node: 1, boot: 2 };

/// A node's reads of a store, each costing a round trip, and of its own execution, which holds nothing loaded.
#[derive(Default)]
struct Store {
    now_ms: Cell<u64>,
    requests: Cell<u64>,
    /// Every object's key.
    keys: RefCell<BTreeSet<String>>,
    /// Each owner record by its key: whether it names this life.
    owners: RefCell<BTreeMap<String, bool>>,
}

impl Store {
    /// An actor the older life held, at its epoch 1, with its first snapshot.
    fn older(&self, actor: &str) {
        self.keys
            .borrow_mut()
            .insert(format!("{}/e1/1.snapshot", actor_prefix(actor)));
        self.keys.borrow_mut().insert(owner_key(actor));
        self.owners.borrow_mut().insert(owner_key(actor), false);
    }

    /// A load claims the actor in this life, at the next epoch, and stores its first snapshot there.
    fn claimed(&self, actor: &str) {
        self.keys
            .borrow_mut()
            .insert(format!("{}/e2/1.snapshot", actor_prefix(actor)));
        self.owners.borrow_mut().insert(owner_key(actor), true);
    }
}

impl NodeReads for Store {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }
    fn view_of(&self, _actor: &str) -> Option<View> {
        None
    }
    fn views(&self) -> BTreeMap<String, View> {
        BTreeMap::new()
    }
    fn of_store(&self, operation: Operation) -> Option<Response> {
        self.requests.set(self.requests.get().saturating_add(1));
        match operation {
            Operation::Get { key } => {
                let Some(&this) = self.owners.borrow().get(&key) else {
                    return Some(Response::Missing);
                };
                let (holder, epoch) = if this { (THIS, 2) } else { (OLDER, 1) };
                let (node, boot) = (holder.node, holder.boot);
                let bytes = format!(r#"{{"holder":{{"node":{node},"boot":{boot}}},"epoch":{epoch}}}"#);
                Some(Response::Found {
                    etag: String::from("e"),
                    bytes: bytes.into_bytes(),
                })
            }
            Operation::List { prefix, token } => {
                let keys = self.keys.borrow();
                let from = token.as_ref().map_or(Bound::Included(&prefix), Bound::Excluded);
                let mut page: Vec<String> = keys
                    .range::<String, _>((from, Bound::Unbounded))
                    .take_while(|key| key.starts_with(&prefix))
                    .take(PAGE.saturating_add(1))
                    .cloned()
                    .collect();
                let more = page.len() > PAGE;
                page.truncate(PAGE);
                let next = page.last().filter(|_| more).cloned();
                Some(Response::Listed { keys: page, next })
            }
            Operation::Put { .. } | Operation::Delete { .. } => Some(Response::Failed(String::from("read only"))),
        }
    }
    fn life(&self) -> Option<Process> {
        Some(THIS)
    }
}

/// The turn at which each app's barrier row was put, by its prefix, once all were or a day has passed.
fn barriers(apps: &[(&str, usize)]) -> Result<BTreeMap<String, u64>, String> {
    let store = Store::default();
    let mut board: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
    for (prefix, count) in apps {
        for at in 0..*count {
            store.older(&format!("{prefix}{at:06}"));
        }
        // The deploy at position 1 is wanted, and its answer asked, as a handler leaves both on the board.
        board.insert(
            format!("wants:{prefix}@{:016x}", 1).into_bytes(),
            1_u64.to_be_bytes().to_vec(),
        );
        board.insert(format!("counts:{prefix}").into_bytes(), Vec::new());
    }
    let pointer = ControlReply::Pointer {
        bundle: String::from("bundle"),
        position: 1,
    };
    let reply = pointer.to_bytes().map_err(|error| format!("{error:?}"))?;
    let mut turns = PointerTurns::default();
    let mut passed: BTreeMap<String, u64> = BTreeMap::new();
    let mut turn = 0_u64;
    while passed.len() < apps.len() && store.now_ms.get() < DAY_MS {
        turn = turn.saturating_add(1);
        let before = store.requests.get();
        let rows: Vec<(Vec<u8>, Vec<u8>)> = board.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        turns
            .begin(&rows, &FactsOf(&store))
            .map_err(|error| format!("{error:?}"))?;
        let mut loaded = Vec::new();
        while let Some(work) = turns.next_work() {
            match work {
                NodeWork::Ask { .. } => turns.heard(Some(reply.clone())),
                NodeWork::Load { actor } => loaded.push(actor),
                NodeWork::Put { key, value } => {
                    if let Some(app) = key.strip_prefix(b"barrier:".as_slice()) {
                        passed.entry(String::from_utf8_lossy(app).into_owned()).or_insert(turn);
                    }
                    board.insert(key, value);
                }
                NodeWork::Remove { key } => {
                    board.remove(&key);
                }
            }
        }
        for actor in loaded {
            store.claimed(&actor);
        }
        let spent = store
            .requests
            .get()
            .saturating_sub(before)
            .saturating_mul(ROUND_TRIP_MS);
        let ms = store
            .now_ms
            .get()
            .saturating_add(spent)
            .saturating_add(PointerTurns::every_ms());
        store.now_ms.set(ms);
    }
    Ok(passed)
}

#[test]
fn an_apps_answer_after_a_restart_waits_on_its_own_share_of_the_reads() -> Result<(), String> {
    let alone = barriers(&[("c-", SMALL)])?;
    let alone = alone
        .get("c-")
        .copied()
        .ok_or("nothing tested: c's barrier never passed with c alone")?;
    let beside = barriers(&[("a-", BIG), ("b-", SMALL), ("c-", SMALL)])?;
    let bound = APPS.saturating_mul(alone).saturating_add(APPS);
    let at = beside.get("c-").copied();
    assert!(
        at.is_some_and(|at| at <= bound),
        "c's deploy answer, asked beside a ({BIG} actors) and b ({SMALL}) after a restart, passed at turn {at:?}; \
         alone it passes at turn {alone}, so its share of the reads bounds it at turn {bound} (S-EVOLVE-03). \
         Every barrier: {beside:?}"
    );
    Ok(())
}
