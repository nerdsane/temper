//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! On one node the barrier is a pointer swap with a drain of moves already sent. Moves go out around a deploy in
//! the seed's order, with its work moving along in small pieces, and the deploy's answer is asked for all the while.
//! Once it is answered, no move decided under the old hash becomes visible: no row under an older position lands in
//! any order's log, and no caller hears of one. Every move sent after the answer runs under the new hash, and the
//! deploy did stop no new move: each move sent around it is answered.
use std::collections::BTreeMap;

use super::deploying::{APP, FIRST, Rule, Run, SECOND, control_body, control_of, move_body, order, scripted};
use crate::Ending;
use temper_kernel::commit::{CommitRecord, MoveReply};
use temper_kernel::control::{ControlReply, ControlRequest};
use temper_sim::{Event, Failure};

const ORDERS: [&str; 4] = ["o0", "o1", "o2", "o3"];
/// How many moves go out on each order before and after the deploy's commit.
const ROUNDS: usize = 3;
/// How many transitions each piece of the drive takes.
const PIECE: usize = 9;
const MOST_POLLS: usize = 400;
const A_SECOND_MS: u64 = 1_000;

/// Once the deploy is answered, holds every later row and answer to its position.
#[derive(Debug, Default)]
struct Barrier {
    /// The deploy's position, once its answer has been heard.
    answered_at: Option<u64>,
    /// How many rows each order had when it was last read before the answer.
    rows_at_answer: BTreeMap<String, usize>,
    rows_now: BTreeMap<String, Vec<CommitRecord>>,
    /// Positions of moves whose callers heard after the answer, by order.
    heard_after: Vec<(String, u64)>,
}

impl Barrier {
    fn check_heard(&self) -> Result<(), String> {
        let Some(deploy) = self.answered_at else {
            return Ok(());
        };
        for (actor, position) in &self.heard_after {
            let log = self.rows_now.get(actor).map_or(&[][..], Vec::as_slice);
            let found = log.iter().find(|commit| commit.position == *position);
            if let Some(commit) = found.filter(|commit| commit.control_position < deploy) {
                return Err(format!(
                    "a caller heard of {actor} at position {position} after the deploy at {deploy} was answered, and \
                     that move ran under position {}",
                    commit.control_position
                ));
            }
        }
        Ok(())
    }
}

impl Rule for Barrier {
    fn view(&mut self, actor: &str, commits: &[CommitRecord]) -> Result<(), String> {
        if let Some(deploy) = self.answered_at {
            let before = self.rows_at_answer.get(actor).copied().unwrap_or_default();
            if let Some(late) = commits
                .iter()
                .skip(before)
                .find(|commit| commit.control_position < deploy)
            {
                return Err(format!(
                    "{actor} at position {}: it landed after the deploy at {deploy} was answered, under position {}",
                    late.position, late.control_position
                ));
            }
        } else {
            self.rows_at_answer.insert(actor.to_owned(), commits.len());
        }
        self.rows_now.insert(actor.to_owned(), commits.to_vec());
        self.check_heard()
    }
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        let Event::Answered { actor, reply, .. } = event else {
            return Ok(());
        };
        if *actor == control_of(APP) {
            if let Ok(ControlReply::Answered { position, .. }) = ControlReply::from_bytes(reply) {
                self.answered_at.get_or_insert(position);
            }
        } else if self.answered_at.is_some()
            && let Ok(MoveReply::Applied { position }) = MoveReply::from_bytes(reply)
        {
            self.heard_after.push((actor.clone(), position));
        }
        self.check_heard()
    }
}

/// Moves work along for one small piece.
fn piece(run: &mut Run<Barrier>) -> Result<(), Failure> {
    let until = run.sim.world().transition() + PIECE;
    run.sim
        .drive(&mut run.checks, |_| true, |world| world.transition() >= until)?;
    Ok(())
}

fn round(run: &mut Run<Barrier>) -> Result<(), Failure> {
    for one in ORDERS {
        let key = run.key();
        run.send(&order(one), &move_body("Touch", &order(one), &key))?;
        piece(run)?;
    }
    Ok(())
}

fn script(run: &mut Run<Barrier>) -> Result<(), Failure> {
    for one in ORDERS {
        run.commits("Open", &order(one))?;
    }
    let proposal = run.admitted(APP, SECOND, FIRST)?;
    let deploy = run.deploy_request(proposal);
    let since = run.checks.tally.ended.len();
    for _ in 0..ROUNDS {
        round(run)?;
    }
    run.send(&control_of(APP), &control_body(&deploy))?;
    let mut position = None;
    let mut polls = 0;
    while run.checks.rule.answered_at.is_none() {
        polls += 1;
        if polls > MOST_POLLS {
            return run.fail("a deploy was asked after again and again, and never answered");
        }
        round(run)?;
        if position.is_none() {
            let control = control_of(APP);
            let mine = run
                .checks
                .tally
                .ended
                .iter()
                .skip(since)
                .find(|one| one.actor == control);
            if let Some(Ok(reply)) = mine.map(|one| one.reply.clone()) {
                match ControlReply::from_bytes(&reply) {
                    Ok(ControlReply::Committed { position: at }) => position = Some(at),
                    other => return run.fail(format!("a deploy of an admitted bundle answered {other:?}")),
                }
            }
        }
        if let Some(deploy) = position {
            run.send(&control_of(APP), &control_body(&ControlRequest::AnswerOf { deploy }))?;
        }
        run.settle()?;
        if polls % 8 == 0 {
            run.pass(A_SECOND_MS)?;
        }
    }
    run.settle()?;
    let ended = run.checks.tally.ended.iter();
    let failed: Vec<&str> = ended
        .filter_map(|one| one.reply.as_ref().err())
        .map(String::as_str)
        .collect();
    if !failed.is_empty() {
        return run.fail(format!("moves sent around a deploy failed: {failed:?}"));
    }
    for one in ORDERS {
        run.runs_under(&order(one), SECOND)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, Barrier::default(), script)
}
