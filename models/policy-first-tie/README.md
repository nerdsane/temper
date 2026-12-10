# What ties the policy-first model to the code's move machine

`src/main.rs` compiles the policy-first model's own `model.rs` and `props.rs` with `temper-kernel`, `temper-policy` and `temper-step`, takes seeded walks of the model's steps, and asks each of the machine a node makes for an app's actor: `MachineFrom<T>`, so `PlatformMachine` over `ServedMachine` over `MoveMachine`, under the production Cedar authorizer (`temper_policy::CedarAuthorizer`), started on its rows (`runs_in`, `recovered`) and asked over rows in memory at the seam (`Txn`). The app is the model's bundle written as statements: a member's group that a grant change takes away and gives back, an owner who opens only what would be its own and closes what its owner field names, a stranger, and an anonymous caller with no person, which the owner field never names. `Input::Deep` is an input of 600 values, past the authorizer's budget of 400, so the authorizer can't decide it.

On every state a walk reaches it asks 24 requests drawn from all the model sends, as writes on a copy of the rows, and each caller's read, and the two must agree on what the caller hears: the refusal's kind and the position of the log it's told, as `write_outcome` and `read_outcome` give them to a caller, or the commit and its position, or a repeat's first receipt. Where the model's answer carries no position (no key, an undeclared action, an input the schema refuses), the machine may tell one only to who the policy lets make that move or who may read the record now, and then only where the log is. Then it takes the step, and what the model wrote the machine must have written, at the same position, and what the model refused must leave the rows as they were. A task's first ask is asked as an `AskedMove`, which must allow what the model's authorizer lets through, and its later commit is sent as a write.

Then each rule named on the command line is taken out of the model in turn and the walks run again, and they must find the two apart: a rule `checks/models-of-the-rest/walks.txt` names is one these walks hold the code to, and `79` passes them. A walk that reached too little fails too.

It holds 11 of the model's 13 rules: `policy_decides_before_the_step`, `a_conflict_goes_only_to_who_may_move`, `a_repeat_comes_before_the_policy`, `a_repeat_comes_before_if_match`, `a_refusal_names_no_position`, `a_statement_of_nothing_holds_nothing`, `a_first_move_is_asked_of_what_it_would_make`, `a_permit_is_decided_again_at_its_commit`, `a_refusal_writes_nothing`, `an_engine_error_never_permits` and `a_read_is_refused_the_same_on_nothing`.

## What it doesn't reach

- `one_decision_waits_per_caller`: a pending decision is the control actor's (`pending_decisions` in `control.rs`), and no move answers one on `main` yet. `Step::AskDecision` isn't taken.
- `a_receipt_shows_what_may_be_read_now`: a receipt on `main` carries its position and no record body, so there is nothing to compare. The machine shows less than the rule allows, which is no break of it.
- What a refusal says beyond its kind and position: who would pass, its remedy, its sentence (`TypedRefusal`). The scenarios read that.
- Faults, a takeover, the dedup window, and more than one record or actor. It's not a scenario and draws no faults. The scenarios that ran the machine under them, `a_stranger_hears_one_answer_to_a_move` and the others under `scenarios/policy/policy-first/`, were retired by decision 204 (a).
- A node's grants as the control actor's log gives them: here a grant change makes the machine again under the other grants, as `MoveTable::policy` hands them, and `ServedMachine`'s following of the control actor isn't walked.

## Tried

Each with the walk at its commit on a workspace, the line it printed:

- With each of the 11 rules out of the model, the walks find the two apart, by the run `79` makes (`RESULTS.md` of the model has each line).
- With eight guards taken out of the code, one at a time on a scratch commit never pushed, the walk fails on each: `run_write`'s `refused_first` of a used key, its repeat before the policy, `asked_first`'s first move and its `of_nothing`, `commit_journaling`'s refusal that writes nothing, `as_its_caller_hears`, `read_of_nothing`, and the Cedar authorizer's budget. `../kernel/stateright/policy-first/RESULTS.md`, "The walk against the code", has what each printed.

The machine numbers positions from 0 and the model counts commits, so the model's `at` of n is the machine's last position n - 1, and none at 0.
