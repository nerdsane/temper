//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! One step cannot disagree with itself, but the machine around it can: in input decoding, a first move's blank record
//! and the generated rule checks. The fixture's fixed list runs through the real machine under the simulator's faults
//! and through the explorer's replay, and both are compared with a key written by hand: the same decisions, the same next
//! records, and a refusal changing nothing. A comparison that exercised nothing proves nothing, so this fails unless
//! every listed action ran, both bounds were reached and each declared action was both applied and refused. The replay
//! here is `replay_moves`, the explorer's walk through the step without its search's `ExploreStep`, which needs a proof a
//! core crate can't give for a real app; `checks/49-one-meaning` runs the explorer's own `replay` on the same list.
//!
//! A request that may have run with no answer leaves its record's state unknown, so the list starts over on a new actor.
//! A list takes a run of answers in a row, so faults come rarely here, and duplicated messages not at all: a request that
//! runs twice is a repeat under its key, S-COMMIT-03's to answer and no reading of the fixture's.
use std::collections::BTreeSet;

use super::fixture::{
    AsWritten, HIGHEST, LOWEST, Line, SPEC, app_of, body_of, ending_of, int, name, run_app, someone, start_counting,
    the_key, without_stamps,
};
use crate::Ending;
use temper_check::one_meaning::{Replayed, replay_moves};
use temper_ir::kinds::principal::Cause;
use temper_ir::schema::{InputSchema, ServerValues};
use temper_ir::values::{Int, OpaqueId, Time, Value};
use temper_kernel::commit::{CommitRecord, MoveReply};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, FaultKind, Options, Request, Scenario, Schedule, World};
use temper_step::{Move, TransitionTable};

struct FixedList {
    lines: Vec<Line>,
    /// Which try at the list this is, and with it which actor.
    attempt: u64,
    next_line: usize,
    in_flight: bool,
    /// What is in flight is a probe, whose answer says nothing of any line, whenever it comes.
    probing: bool,
    probes: u64,
    /// Lines answered as applied whose commit has not been read yet, by position.
    unread: Vec<(u64, usize)>,
    applied_by: BTreeSet<String>,
    refused_by: BTreeSet<String>,
    counts: BTreeSet<Value>,
}

impl FixedList {
    fn new() -> Self {
        Self {
            lines: the_key(),
            attempt: 0,
            next_line: 0,
            in_flight: false,
            probing: false,
            probes: 0,
            unread: vec![],
            applied_by: BTreeSet::new(),
            refused_by: BTreeSet::new(),
            counts: BTreeSet::new(),
        }
    }
    fn actor(&self) -> String {
        format!("fixture-{}", self.attempt)
    }
    fn finished(&self) -> bool {
        self.next_line == self.lines.len() && self.unread.is_empty()
    }
    fn start_over(&mut self) {
        self.attempt += 1;
        self.next_line = 0;
        self.unread.clear();
        self.applied_by.clear();
        self.refused_by.clear();
        self.counts.clear();
    }
    /// What this run must have exercised for its comparison to mean anything.
    fn exercised(&self) -> Result<(), String> {
        if !self.finished() {
            return Err(format!(
                "only {} of {} listed actions ran, on try {}",
                self.next_line,
                self.lines.len(),
                self.attempt
            ));
        }
        for bound in [LOWEST, HIGHEST] {
            if !self.counts.contains(&int(bound)) {
                return Err(format!("the counter never reached its bound {bound}"));
            }
        }
        for action in &app_of(SPEC).actions {
            let action = action.name.as_str();
            if !self.applied_by.contains(action) {
                return Err(format!("{action} was never applied"));
            }
            if !self.refused_by.contains(action) {
                return Err(format!("{action} was never refused"));
            }
        }
        Ok(())
    }
    /// One line's answer from the machine against the key.
    fn answered(&mut self, reply: &[u8]) -> Result<(), String> {
        let Some(line) = self.lines.get(self.next_line).cloned() else {
            return Ok(());
        };
        let reply = MoveReply::from_bytes(reply).map_err(|why| format!("a reply does not read: {why:?}"))?;
        match (&reply, &line.next) {
            (MoveReply::Applied { position }, Some(_)) => {
                self.applied_by.insert(line.action.clone());
                self.unread.push((*position, self.next_line));
            }
            (MoveReply::Refused { .. }, None) => {
                self.refused_by.insert(line.action.clone());
            }
            (reply, _) => {
                return Err(format!(
                    "line {} of the key, {} {:?}: the machine said {reply:?}, and the key {}",
                    self.next_line,
                    line.action,
                    line.input,
                    if line.next.is_some() { "applied" } else { "refused" },
                ));
            }
        }
        self.next_line += 1;
        Ok(())
    }
}

impl Scenario for FixedList {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        if self.in_flight || self.finished() {
            return None;
        }
        let actor = self.actor();
        // With a commit still to read and its holder gone, a request nothing depends on brings the actor back.
        let line = self.lines.get(self.next_line).filter(|_| self.unread.is_empty());
        let body = match line {
            Some(line) => {
                let key = format!("{actor}-line-{}", self.next_line);
                body_of(&line.action, &actor, line.input.clone(), key)
            }
            None => {
                self.probes += 1;
                body_of("explode", &actor, vec![], format!("{actor}-probe-{}", self.probes))
            }
        };
        self.in_flight = true;
        self.probing = line.is_none();
        Some(Request { actor, body })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, reply, .. } if *actor == self.actor() => {
                self.in_flight = false;
                if !self.probing {
                    self.answered(reply)?;
                }
            }
            Event::NotAnswered {
                actor, may_have_run, ..
            } if *actor == self.actor() => {
                self.in_flight = false;
                if *may_have_run {
                    self.start_over();
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// A commit the machine answered for holds the record the key says, and is the only change to it.
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        if self.unread.is_empty() {
            return Ok(());
        }
        let actor = self.actor();
        for node in world.nodes() {
            let Ok(Some(rows)) = node.rows(&actor, LOG_PREFIX) else {
                continue;
            };
            let commits: Result<Vec<CommitRecord>, _> =
                rows.iter().map(|(_, row)| CommitRecord::from_row(row)).collect();
            let commits = commits.map_err(|why| format!("a row of {actor}'s log does not read: {why:?}"))?;
            let mut still = vec![];
            for (position, index) in std::mem::take(&mut self.unread) {
                let Some(commit) = commits.iter().find(|commit| commit.position == position) else {
                    still.push((position, index));
                    continue;
                };
                let line = &self.lines[index];
                let written = commit.written.iter().find(|written| written.id.as_str() == actor);
                let held = written.map(|written| without_stamps(&written.fields));
                if commit.action.as_str() != line.action || held != line.next {
                    return Err(format!(
                        "line {index} of the key, {} {:?}: the machine committed {} with {held:?}, and the key says {:?}",
                        line.action,
                        line.input,
                        commit.action.as_str(),
                        line.next
                    ));
                }
                if let Some(count) = held.as_ref().and_then(|fields| fields.get(&name("count"))) {
                    self.counts.insert(count.clone());
                }
            }
            self.unread = still;
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.finished()
    }
}

/// Each line the step can be asked, as a move: a line whose input its schema refuses is the machine's alone, since no
/// such move can reach a step.
fn moves_of(lines: &[Line], table: &TransitionTable) -> Vec<(usize, Move)> {
    let now = Time(Int::from_i128(1_000));
    let record = OpaqueId::new("fixture".to_owned());
    let server = ServerValues {
        principal: someone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    let no_input = InputSchema { keys: vec![] };
    let mut moves = vec![];
    for (index, line) in lines.iter().enumerate() {
        let action = name(&line.action);
        let schema = table
            .app()
            .action(&name("Counter"), &action)
            .map_or(&no_input, |declared| &declared.input);
        if let Ok(input) = schema.check_request(&line.input, &server) {
            moves.push((
                index,
                Move {
                    set: name("Counter"),
                    action,
                    record: record.clone(),
                    input,
                    now: now.clone(),
                    principal: someone(),
                    cause: Cause::Request,
                },
            ));
        }
    }
    moves
}

/// The explorer's replay of the same list against the key.
fn explorer_reads_the_key(lines: &[Line]) -> Result<(), String> {
    let table = TransitionTable::new(app_of(SPEC));
    let moves = moves_of(lines, &table);
    let only_moves: Vec<Move> = moves.iter().map(|(_, one)| one.clone()).collect();
    let replayed = replay_moves(&table, &only_moves).map_err(|defect| format!("the replay stopped: {defect:?}"))?;
    if replayed.len() != moves.len() {
        return Err(format!(
            "the explorer's replay read {} of {} listed moves",
            replayed.len(),
            moves.len()
        ));
    }
    for ((index, _), read) in moves.iter().zip(replayed) {
        let line = &lines[*index];
        let held = match read {
            Replayed::Applied { next } => Some(without_stamps(&next)),
            Replayed::Refused => None,
        };
        if held != line.next {
            return Err(format!(
                "line {index} of the key, {} {:?}: the explorer's replay left {held:?}, and the key says {:?}",
                line.action, line.input, line.next
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    start_counting();
    let mut list = FixedList::new();
    let mut options = Options {
        steps: 40_000,
        ..Options::default()
    };
    options.faults.retain(|kind| *kind != FaultKind::MessageDuplicated);
    options.rates = options.faults.iter().map(|kind| (*kind, 1)).collect();
    let (sim, failure) = run_app::<AsWritten>(seed, options, &mut list);
    let last = list.exercised().and_then(|()| explorer_reads_the_key(&list.lines));
    ending_of(&sim, failure, last)
}
