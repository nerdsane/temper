//! A calling module as a durable function, decisions 28 to 30 and S-MODULE-11: the kernel runs it
//! after the commit that asked for it, each call goes through the single egress adapter and is journaled, and
//! after a crash the function replays recorded replies. Its call steps are 4.6's, whose Begin,
//! EndCall, Query, GotStatus and Unsettled act on an egress call as on a plain one. The protocol has
//! no text for a run yet, so what is here reads S-MODULE-11 onto 4.6's steps (RESULTS, proposals).
//!
//! The run code is kept in one place, so a reversal of decision 28 deletes it whole; what stays
//! elsewhere is the Run, EgressCall and RunEnd arms of the fold, of valid and of the properties.

use crate::model::*;

/// What the egress adapter's function returns to a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EgressReply { MorePages, LastPage, Failed, Unknown }

/// What a function does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleStep { CallEgress(RequestDigest), Return(RunResult) }

/// The module's contract: its most calls (S-MODULE-11).
pub const MOST_CALLS: Place = 2;

/// The calling module of this model: the paging loop of decision 30, a function of the replies
/// handed back to it and of nothing else. It asks for a page, and for the next while there is one.
pub fn paging_module(replies: &[EgressReply]) -> ModuleStep {
    match replies {
        [] => ModuleStep::CallEgress(1),
        [EgressReply::MorePages] => ModuleStep::CallEgress(2),
        [EgressReply::LastPage] | [EgressReply::MorePages, EgressReply::LastPage] => ModuleStep::Return(RunResult::Complete),
        _ => ModuleStep::Return(RunResult::Incomplete),
    }
}

/// The spec's table: the move a run's result feeds. The function has no say in it (S-MODULE-06).
pub fn move_the_spec_picks(result: RunResult) -> SpecMove {
    match result {
        RunResult::Complete => SpecMove::TakeTheAnswer,
        RunResult::Incomplete | RunResult::RequestDiffered => SpecMove::TakeTheFailurePath,
    }
}

/// Where a fresh instance of a run's function gets to, replaying its journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replay { CallsEgress { place: Place, request: RequestDigest }, WaitsForAReply, Returned(RunResult), RequestDiffers }

/// One run in 3.2's fold, as S-MODULE-11 adds it. `result` is its final outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RunState { pub destination: DestinationId, pub result: Option<RunResult> }

impl FoldedLog {
    pub fn run(&self, run: RunId) -> Option<RunState> {
        self.runs.iter().find(|entry| entry.0 == run).map(|entry| entry.1)
    }
    /// A run is in flight from its first egress call until its final outcome (S-WORK-07: a whole run counts as one).
    pub fn run_is_in_flight(&self, run: RunId, state: &RunState) -> bool {
        state.result.is_none() && self.calls.iter().any(|(call_id, _)| call_id.is_of_the_same_move(&run))
    }
    /// G-ONE: another effect of the record is in flight, a run's calls and the run itself being one effect.
    pub fn another_effect_is_in_flight(&self, call_id: CallId) -> bool {
        let another_call = self.calls.iter().any(|(other, call)| !other.is_of_the_same_move(&call_id) && call.is_in_flight());
        let another_run = self.runs.iter().any(|(run, state)| !run.is_of_the_same_move(&call_id) && self.run_is_in_flight(*run, state));
        another_call || another_run
    }
    /// A fresh instance of the run's function, from its first line, in this journal: the kernel
    /// hands back each journaled reply by place (S-MODULE-11). A function reads nothing else, so
    /// an instance has no memory of its own to model: after a crash the next step replays.
    pub fn replay_the_function(&self, run: RunId) -> Replay {
        let mut replies = vec![];
        loop {
            let place = replies.len() as Place + 1;
            match paging_module(&replies) {
                ModuleStep::Return(result) => return Replay::Returned(result),
                ModuleStep::CallEgress(request) => match self.call(run.at_place(place)) {
                    None => return Replay::CallsEgress { place, request },
                    Some(call) if call.request != request => return Replay::RequestDiffers,
                    Some(call) => match call.reply_to_the_function() {
                        Some(reply) => replies.push(reply),
                        None => return Replay::WaitsForAReply,
                    },
                },
            }
        }
    }
}

impl CallsModel {
    /// A run's function reaches an egress call its journal does not hold, and the runner asks the
    /// actor to journal its start: EgressCall, whose rechecked reply is the go-ahead for SendCall. It
    /// runs only from a view that holds the Run move, so only after its commit (decision 29's first rule).
    pub(crate) fn start_egress_call(&self, state: &KernelState, node: Node, run: RunId) -> Option<KernelState> {
        if !self.calls_use_egress() { return None; } // OUTSIDE_CALL
        if !self.is_serving(state, node) { return None; } // Serving
        let view = self.view_fold(state, node);
        if view.run(run)?.result.is_some() { return None; }
        let Replay::CallsEgress { place, request } = view.replay_the_function(run) else { return None };
        let call_id = run.at_place(place);
        self.stage(state, node, RecordKey::Begin(call_id, 1), RecordOp::EgressCall(call_id, request)) // valid: G-ONE
    }

    /// A run's function returns, or a replay's request differs from the journal: the run's final
    /// outcome, with the move the spec picks for it (decision 29's fourth rule).
    pub(crate) fn finish_run(&self, state: &KernelState, node: Node, run: RunId) -> Option<KernelState> {
        if !self.calls_use_egress() { return None; } // OUTSIDE_CALL
        if !self.is_serving(state, node) { return None; } // Serving
        let view = self.view_fold(state, node);
        if view.run(run)?.result.is_some() { return None; }
        let result = match view.replay_the_function(run) {
            Replay::Returned(result) => result,
            Replay::RequestDiffers => RunResult::RequestDiffered,
            _ => return None,
        };
        self.stage(state, node, RecordKey::RunEnd(run), RecordOp::RunEnd(run, result, move_the_spec_picks(result)))
    }
}
