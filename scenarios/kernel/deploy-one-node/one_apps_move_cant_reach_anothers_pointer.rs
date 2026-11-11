//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! A row of a node's board is text, so S-TENANT-01's type rule doesn't reach it. So a machine names only a row's kind,
//! and the host writes the key from the handle it minted for the move: nothing a move holds can name another app's row.
//! Three apps run on one node through the real machine and the real board: two of one tenant, and one of another tenant
//! with the first one's app id. One app's deploy moves its own pointer alone. The others' moves run under what their own
//! control logs name, each pointer row on the board is under its own app's key and names its own app's head, and the
//! same holds once the second app deploys, after a restart, and under the seed's faults and workload.
use super::deploying::{
    APP, FIRST, NODE, OTHER_APP, PAST_ANY_LEASE_MS, Rule, Run, SECOND, THIRD, control_body, held, move_body,
    on_one_node, order, order_named, other_order, scope_of, scripted_with,
};
use crate::Ending;
use temper_kernel::commit::CommitRecord;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_sim::{Failure, Options, Request, Schedule, Step};

/// Another tenant's app, with the first one's app id.
const OTHER_TENANT: u128 = 8;
const STEPS_UNDER_FAULTS: usize = 1_500;
const ORDERS: [&str; 3] = ["a", "b", "c"];

/// The runtime's name of an actor of the other tenant's app.
fn elsewhere(of: &str) -> String {
    format!("t{OTHER_TENANT:032x}-a{APP:032x}-{of}")
}

fn the_options(steps: usize) -> Options {
    let mut options = on_one_node(steps);
    options.apps.push((elsewhere(CONTROL_ACTOR), held()));
    options
}

/// What every move of each app may run under: the bundles its own control log has named, and no other app's.
#[derive(Debug, Default)]
struct OwnPointerOnly {
    working: bool,
    keys: u64,
    /// The bundles the second app's control log has named so far.
    second_named: Vec<&'static str>,
}

impl OwnPointerOnly {
    fn may_run(&self, actor: &str) -> Option<Vec<&'static str>> {
        if actor.starts_with(&elsewhere("")) {
            return Some(vec![FIRST]);
        }
        if actor.starts_with(&scope_of(OTHER_APP)) {
            let mut named = vec![FIRST];
            named.extend(self.second_named.iter().copied());
            return Some(named);
        }
        actor.starts_with(&scope_of(APP)).then(|| vec![FIRST, SECOND])
    }
}

impl Rule for OwnPointerOnly {
    fn view(&mut self, actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
        let Some(may) = self.may_run(actor) else {
            return Ok(());
        };
        for commit in commits {
            if !may.contains(&commit.bundle.as_str()) {
                return Err(format!(
                    "{actor} committed at {} under {}, which its own app's control log never named",
                    commit.position, commit.bundle
                ));
            }
        }
        Ok(())
    }

    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        self.keys += 1;
        let of = ORDERS[rng.choose(ORDERS.len())];
        let actor = match rng.choose(3) {
            0 => order(of),
            1 => other_order(of),
            _ => elsewhere(&order_named(of)),
        };
        let action = if rng.choose(2) == 0 { "Open" } else { "Touch" };
        let body = move_body(action, &actor, &format!("work-{}", self.keys));
        Some(Request { actor, body })
    }
}

/// What this app's control actor's pointer names, asked as any caller would.
fn head_of(run: &mut Run<OwnPointerOnly>, control: &str) -> Result<String, Failure> {
    let reply = run.ask_again(control, &control_body(&ControlRequest::Pointer))?;
    match ControlReply::from_bytes(&reply) {
        Ok(ControlReply::Pointer { bundle, .. }) => Ok(bundle),
        other => run.fail(format!(
            "{control} was asked for its pointer, and it answered {other:?}"
        )),
    }
}

/// Each app's moves run under its own head, and every pointer row on the board is its own app's and names that head.
fn each_its_own(run: &mut Run<OwnPointerOnly>, heads: [(&str, &str); 3]) -> Result<(), Failure> {
    for (prefix, head) in heads {
        let control = format!("{prefix}{CONTROL_ACTOR}");
        let named = head_of(run, &control)?;
        if named != head {
            return run.fail(format!("{control}'s pointer names {named}, and it must name {head}"));
        }
        run.runs_under(&format!("{prefix}{}", order_named("a")), head)?;
    }
    let board = run
        .sim
        .world()
        .nodes()
        .iter()
        .find(|node| node.id() == NODE)
        .map(|node| node.board());
    for (key, value) in board.unwrap_or_default() {
        let Some(app) = key.strip_prefix(b"pointer:".as_slice()) else {
            continue;
        };
        let Some((_, head)) = heads.iter().find(|(prefix, _)| prefix.as_bytes() == app) else {
            return run.fail(format!(
                "the board has a pointer row {:?}, which is no app's key",
                String::from_utf8_lossy(&key)
            ));
        };
        if !value.windows(head.len()).any(|part| part == head.as_bytes()) {
            return run.fail(format!(
                "the pointer row {:?} does not name {head}, which its own app's control log does",
                String::from_utf8_lossy(&key)
            ));
        }
    }
    Ok(())
}

fn script(run: &mut Run<OwnPointerOnly>) -> Result<(), Failure> {
    let (first, second, other) = (scope_of(APP), scope_of(OTHER_APP), elsewhere(""));
    for prefix in [&first, &second, &other] {
        run.commits("Open", &format!("{prefix}{}", order_named("a")))?;
    }
    each_its_own(run, [(&first, FIRST), (&second, FIRST), (&other, FIRST)])?;
    run.deployed(APP, SECOND, FIRST)?;
    each_its_own(run, [(&first, SECOND), (&second, FIRST), (&other, FIRST)])?;
    run.checks.rule.second_named.push(THIRD);
    run.deployed(OTHER_APP, THIRD, FIRST)?;
    each_its_own(run, [(&first, SECOND), (&second, THIRD), (&other, FIRST)])?;
    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.settle()?;
    each_its_own(run, [(&first, SECOND), (&second, THIRD), (&other, FIRST)])?;
    run.checks.rule.working = true;
    run.sim.run(&mut run.checks)
}

pub fn run(seed: u64) -> Ending {
    scripted_with(seed, the_options(STEPS_UNDER_FAULTS), OwnPointerOnly::default(), script)
}
