//! An authorize whose record's actor was never heard is unavailable, not answered (S-READ-02, task
//! t-v2-authorize-200-with-nothing-decided). SPEC lists `POST /api/authorize` as "one answer per asked move in order,
//! decided at a named position, or for an absent id from the initial action's check": an answer the actor never gave
//! decides nothing at any position. Offered seed 0 at dfabae9506 showed the route answering 200 with every move
//! `"unknown":true` when its ask of the record's actor ended with no reply (never ran, or may have run): a 200 no move of
//! which was decided.
//!
//! The run installs the counter as `turns` in the first tenant through the front with the seed's faults held, as
//! an_authorize_asks_a_record_once does, and then ends the faults: what it places is one ask that cannot reach its actor,
//! between two nodes it picks, and under the seed's faults the nodes restart every few seconds (DST-FINDINGS of
//! t-v2-request-unended-in-8-tries: 139 of 173 lives in 282 s ended at the startup probe), so neither node would last the
//! try. Then, a try at a time, on two fresh records each:
//! - the actor of the record the try cuts off is loaded on a started node that holds none of the app's control actor,
//!   the tenant's log and the cluster's log, and the other record's actor on another started node (`Step::Load`, as a wake loads one), a
//!   lease passes, the tenant's person starts both, and the try reads which nodes hold their actors (`World::owner`);
//! - the node that holds the other record's actor, started and admitting, is the front, and nodes other than the
//!   holder hold the app's control actor, the tenant's log and the cluster's log, so the front's asks of them are
//!   answered and its ask of the cut-off record is the one that cannot be;
//! - the person asks the front alone, once, `POST /api/authorize` about the other record's `bump`: what it is told is
//!   the decision a later authorize of that bump must repeat;
//! - from then on no life of the front opens a connection to the holder, and one it had open breaks
//!   (`Sim::cut_connections`, `Step::NetBreak`), the network only, as grants_cut_off.rs cuts;
//! - the person asks the front alone, once, `POST /api/authorize` about both records' `bump`, and once the cut ends,
//!   asks it again at any front.
//!
//! What it holds the run to: an answer of 200 that says any move's decision is unknown breaks it; 503 holds, and then the
//! authorize asked again must decide both moves, the other record's as it was decided alone. A try is placed only if
//! the holder's owner record is what it was at the cut and the answer is not a decision of each move (the ask reached
//! the actor after all): a try not placed ends its cut and the next goes on fresh records, up to `TRIES`, after which
//! the run says "nothing tested" and fails.
//!
//! check = "an_authorize_that_decided_nothing_is_unavailable"
//! covers = ["S-READ-02"]
//! route = "dst"

use std::cell::Cell;
use std::rc::Rc;

use temper_api::ApiAnswer;
use temper_kernel::platform::{CLUSTER_LOG, PlatformMachine};
use temper_sim::{Failure, Sim, Step};

use super::{Asking, BUMP, Ends, RECORD, START, Signer, answers_of, app_at, ended, failed, said};
use crate::Ending;
use crate::suite::apps::{self, move_path};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// How many fresh records the run tries before it says nothing was tested.
const TRIES: usize = 8;

pub fn an_authorize_that_decided_nothing_is_unavailable(seed: u64) -> Ending {
    let mut run = match apps::counter()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|counter| Run::start_set_up_before_the_faults(seed, vec![("turns", counter)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = undecided(&mut run);
    run.ended(judged.err())
}

fn undecided(run: &mut Run) -> Result<(), Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let Some((place, app, made)) = run
        .more
        .first()
        .copied()
        .flatten()
        .and_then(|place| app_at(run, place).map(|(app, made)| (place, app, made)))
    else {
        return Err(failed(
            run,
            "nothing tested: the first tenant does not have the counter installed through the front".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let person = Signer {
        issuer: made.issuer.clone(),
        subject: person_of(0, &made.tenant),
    };
    let mut asking = Asking {
        quiet: true,
        tries: Rc::new(Cell::new(0)),
        last: Rc::default(),
    };
    // The actors the route asks other than the record's, by name and as the run says them: the app's control actor, the
    // tenant's platform log as a node's runtime names it (temper-kernel's `platform_log_name`), and the cluster's log.
    let asked_too = [
        (place.control(), "the control actor"),
        (format!("t{:032x}-platform", place.tenant), "the tenant's log"),
        (CLUSTER_LOG.to_owned(), "the cluster's log"),
    ];
    let bump = |id: &str| format!(r#"{{"set":"{RECORD}","id":"{id}","action":"bump","input":{BUMP}}}"#);
    let mut missed = vec![];
    for at in 0..TRIES {
        // Two fresh records a try: `record`, whose actor the front is cut off from, and `heard`, whose actor the front
        // holds.
        let (record, heard) = (format!("u{at}-{seed}"), format!("v{at}-{seed}"));
        // `record`'s actor is loaded on a started node that holds none of those, as a wake loads one, and a lease passes
        // for it to be taken up there: a fresh actor goes to the node with the most room, which may be the control
        // actor's, and a try there can't place its cut (seed 0 put all eight there). The route asks the others before
        // the record's actor, so a front cut off from one is told 503 before it asks the record's actor at all.
        // `heard`'s actor is loaded on another started node, which is the front.
        let busy: Vec<Option<u64>> = asked_too
            .iter()
            .map(|(name, _)| run.sim.world().owner(name).and_then(|(node, _)| node))
            .collect();
        let up: Vec<u64> = run
            .sim
            .world()
            .nodes()
            .iter()
            .filter(|view| view.admitting() && !view.stalled() && view.hears_its_commits())
            .map(temper_sim::NodeView::id)
            .collect();
        let room = up.iter().copied().find(|node| !busy.contains(&Some(*node)));
        let other = up.iter().copied().find(|node| Some(*node) != room);
        for (node, id) in [(room, &record), (other, &heard)] {
            if let Some(node) = node {
                let actor = Sim::<PlatformMachine>::runtime_actor(&place.record(RECORD, id));
                run.apply(Step::Load(node, actor))?;
            }
        }
        let (lease_ms, every) = (run.sim.lease_ms(), run.swarm.nodes.clone());
        run.sim.pass(lease_ms, &every, &mut run.judge)?;
        let mut unstarted = None;
        for id in [&record, &heard] {
            let path = move_path(&app, RECORD, id, "start");
            let started = ended(
                run,
                &mut asking,
                (&person, Ends::Answered),
                (&path, &format!("start-{id}")),
                START,
            )?;
            if !started.as_ref().is_some_and(front::done) {
                unstarted = Some(format!("{id}'s start was told {}", said(started.as_ref())));
                break;
            }
        }
        if let Some(why) = unstarted {
            missed.push(why);
            continue;
        }
        let actor = place.record(RECORD, &record);
        let world = run.sim.world();
        let owned = world.owner(&actor);
        let held_on = owned.and_then(|(node, _)| node);
        let heard_on = world.owner(&place.record(RECORD, &heard)).and_then(|(node, _)| node);
        let shared = asked_too
            .iter()
            .find(|(name, _)| world.owner(name).and_then(|(node, _)| node) == held_on)
            .map(|(_, said)| *said);
        let front_node = heard_on.filter(|front| {
            Some(*front) != held_on
                && world
                    .nodes()
                    .iter()
                    .any(|view| view.id() == *front && view.admitting() && !view.stalled() && view.hears_its_commits())
        });
        let (Some(held_on), Some(front_node)) = (held_on, front_node) else {
            missed.push(format!(
                "{record}: held on {held_on:?}, and {heard} on {heard_on:?}, not another started node"
            ));
            continue;
        };
        if let Some(shared) = shared {
            missed.push(format!("{record}: its holder, node {held_on}, holds {shared} too"));
            continue;
        }
        // What `heard`'s bump is told before the cut, asked alone: the decision a later authorize of it must repeat.
        let alone = format!(r#"{{"app":"{app}","moves":[{}]}}"#, bump(&heard));
        let heard_alone = asked_at(run, &person, front_node, &alone)?;
        let decided = heard_alone
            .as_ref()
            .filter(|answer| front::done(answer) && Ends::Known.by(answer))
            .and_then(answers_of)
            .and_then(|objects| objects.into_iter().next());
        let Some(decided) = decided else {
            missed.push(format!(
                "{heard}'s bump asked alone at node {front_node} was told {}",
                said(heard_alone.as_ref())
            ));
            continue;
        };
        run.sim.cut_connections((front_node, held_on), u64::MAX);
        if run.sim.linked(front_node, held_on) {
            run.apply(Step::NetBreak(front_node, held_on))?;
        }
        let both = format!(r#"{{"app":"{app}","moves":[{},{}]}}"#, bump(&heard), bump(&record));
        let answer = asked_at(run, &person, front_node, &both)?;
        let owned_now = run.sim.world().owner(&actor);
        let now = run.sim.world().elapsed_ms();
        run.sim.cut_connections((front_node, held_on), now);
        let Some(answer) = answer else {
            missed.push(format!("{record}: the authorize at node {front_node} was told nothing"));
            continue;
        };
        let text = String::from_utf8_lossy(&answer.body).into_owned();
        if owned_now != owned {
            missed.push(format!(
                "{record}: its owner record said {owned:?} at the cut and {owned_now:?} after"
            ));
            continue;
        }
        if front::unavailable(&answer) {
            eprintln!(
                "note: {heard} and {record}, held on nodes {front_node} and {held_on}, asked at node {front_node} cut off \
                 from node {held_on}: told 503 {text}"
            );
            // Asked again once the cut ended, the authorize decides both, and `heard`'s as it was decided alone.
            let again = ended(run, &mut asking, (&person, Ends::Known), ("/api/authorize", ""), &both)?;
            let first = again
                .as_ref()
                .filter(|answer| front::done(answer) && Ends::Known.by(answer))
                .and_then(answers_of)
                .and_then(|objects| objects.into_iter().next());
            if first.as_ref() == Some(&decided) {
                return Ok(());
            }
            return Err(failed(
                run,
                format!(
                    "an authorize of {heard}'s bump and {record}'s, asked again once its cut ended, was told {}, where \
                     {heard}'s answer should be {decided}, as its bump asked alone before the cut was told",
                    said(again.as_ref())
                ),
            ));
        }
        if front::undecided(&answer) {
            return Err(failed(
                run,
                format!(
                    "an authorize of {heard}'s bump and {record}'s at node {front_node}, which holds {heard}'s actor and \
                     is cut off from node {held_on} that holds {record}'s, was told 200 {text}: it decided a move at no \
                     position, where it should be told 503 unavailable"
                ),
            ));
        }
        if front::done(&answer) {
            missed.push(format!(
                "{record}: the authorize at node {front_node} reached its actor: {text}"
            ));
            continue;
        }
        return Err(failed(
            run,
            format!(
                "an authorize of {heard}'s bump and {record}'s at node {front_node}, cut off from node {held_on} that \
                 holds {record}'s actor, was told {} {text}, where it should be told 503 unavailable",
                answer.status
            ),
        ));
    }
    Err(failed(
        run,
        format!(
            "in {TRIES} tries, none placed its cut: nothing tested ({})",
            missed.join("; ")
        ),
    ))
}

/// One authorize asked at `node`'s front alone, once, signed by the person at the sim's time.
fn asked_at(run: &mut Run, person: &Signer, node: u64, body: &str) -> Result<Option<ApiAnswer>, Failure> {
    let credential = person
        .issuer
        .signed(&Claims::of(AUDIENCE, &person.subject, run.sim.world().elapsed_ms()));
    run.once_at_a_front(node, front::post("/api/authorize", "", Some(&credential), body))
}
