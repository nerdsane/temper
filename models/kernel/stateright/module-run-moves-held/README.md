# The module-run-moves-held model

`../module-run-held` with the two ends of a calling module's run that its record sees: the move that asks for the run, and the move the spec takes from the run's end. `../module-run-held` starts with the run already asked and ends at a take that only says whether some move was made. This model starts before the asking move and ends in the run's done move, its failed move, or a journaled refusal. It holds S-MODULE-11's "runs only after the commit of the move that asked for it is confirmed", with S-MODULE-09's failed run, and the handler an agent run needs, written as S-MODULE-06's candidates by guard over the result: v1's run always ended in its done move or its failed move. S-MODULE-06 leaves the candidates and their guards to the spec's author, so the three rules of that handler are the app's, not the kernel's steps. It is checked to a stated size and proves nothing for any size.

An app's agent run is one such run (decision 166): its own calling module calls its own declared destination, which starts the agent, and the run's result comes back as the module's result, which the spec turns into the run's done move or its failed move. Nothing here is an agent's own, and nothing in the kernel is run-specific: this is any calling module whose asking move names a move for its answer and one for its failure.

## What it is

As `../module-run-held`: one actor, one record and one run. The module asks one egress call at a time and is a function of its journal (`next_of`). A crash loses the instance and any answer on its way, and a later life runs the module again from its first line. `props.rs` reads the journal, the record's status, where the asking commit stands, what the destination received and four ghosts, and never `next_of` directly (three properties reach it through `at_rest` or `next_state`, as in `../module-run-held`).

What it adds:

- **The asking move.** `Ask` appends the asking move's commit and leaves the record waiting; `Confirm` confirms it. A crash may lose an unconfirmed commit (`CrashLosingTheAsk`), and with it everything the log held after it, so that move never happened and the record is back where it was. No runner step comes before `Ask`.
- **The run's result.** The module's result says whether the run answered: `Ended::Result { ok: true }` when its last egress call answered, `Ended::Result { ok: false }` when its last call failed, was refused or ended unknown. `Ended::Failed` is a run that ended with no result, as in `../module-run-held` (past its most calls, a request that differs, a cancel, an owner's erasure).
- **The handler.** `Take` takes the first candidate whose guard holds over the result and the record as it stands: the done move for a result that holds an answer, the failed move for a result that says the run failed or for a run with no result. A late end, the record moved on, is journaled refused (`Took::NoMove`), as before.

## Promises and what fails without each rule

`../module-run-held`'s sixteen rules, unchanged, and four new ones:

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_run_starts_after_its_asking_commit_is_confirmed` | S-MODULE-11 | `nothing_is_sent_for_a_move_that_never_happened` |
| `the_done_move_takes_only_an_answer` | S-MODULE-06 | `the_done_move_only_from_an_answer` |
| `a_result_that_says_the_run_failed_takes_the_failed_move` | S-MODULE-06 | `a_run_its_move_started_ends_in_one_of_its_moves` |
| `a_run_with_no_result_takes_the_failed_move` | S-MODULE-06, S-MODULE-09 | the same |

New properties: `nothing_is_sent_for_a_move_that_never_happened`, `nothing_is_sent_before_its_asking_commit_is_confirmed` (a ghost `observe` sets when a request reaches the destination while the asking commit is not confirmed), `the_done_move_only_from_an_answer`, `the_failed_move_only_from_a_run_that_failed`, `a_run_takes_at_most_one_move`, and `a_run_its_move_started_ends_in_one_of_its_moves`: with nothing left to do, a record whose asking move committed is out of the status that move left. `every_run_ends_in_what_the_journal_says` now holds of a run whose asking move was confirmed, since a lost one has no run. New witnesses: each end reached (`a_run_ends_in_its_done_move`, `a_run_whose_result_says_it_failed_ends_in_its_failed_move`, `a_run_with_no_result_ends_in_its_failed_move`), `an_asking_move_lost_before_its_commit_was_confirmed`, and `a_run_a_crash_cut_ends_in_one_of_its_moves`.

## Readings

- **A result that says the run failed.** SPEC's S-MODULE-06 maps each outcome of a run to "an ordered list of candidate moves", the first "whose guard holds over the result and the current state" taken, and "nothing moves when there is no answer". This model takes the result to carry whether the run answered, so a run whose destination failed has a result, and its failed move is the candidate whose guard holds. `work/module-calls`'s kernel (`commit.rs`, `module_call_ended`) has one path per outcome, and a module that answers nothing takes none (`ModuleEnded::Answered(None) => None`), which is SPEC's own path: S-MODULE-02's "either no answer or one answer" and S-MODULE-06's "nothing moves when there is no answer". A run whose module says it failed by answering nothing is, under that path, this model without `a_result_that_says_the_run_failed_takes_the_failed_move` (the plant `a-result-that-says-the-run-failed-moves-nothing`): SPEC allows it, and the record then waits after its run has ended, where v1's record took its failed move. So the property `a_run_its_move_started_ends_in_one_of_its_moves` is what an agent run needs, not what SPEC promises today. How the code says such a result, a module's no taking the failure path (`work/gaps-module-no`, held for Sesh: it reverses S-MODULE-06's "nothing moves when there is no answer") or a typed result whose candidates are guarded, is not this model's to choose; either keeps every property here.
- **A lost asking commit.** S-MODULE-11's planted defect, "start a calling module before its move's commit is confirmed, and crash the holder so a call went out for a move that never happened", is `CrashLosingTheAsk` after a start the rule refuses.

## What it leaves out

As `../module-run-held`: the fence and a replaced holder's late write, which `calls` holds; S-WORK-07's resend and status query; sealing, an erasure being one step; limits past most calls; a quarantined record's pause; two modules; a reply's byte bound; what a cancel does to a call already sent. It also leaves out what the done and failed moves write (the answer's fields, the failure's), a second ask of the same record, and the policy that lets a module's answer make each move (S-POLICY-02's `by_module_answer`).

## How the code is tied

Nothing is tied: no code on `main` runs a calling module (`docs/NOT-WIRED.md`, "A calling module through the module step"). `work/module-calls` (R102) runs one and takes its outcome by `module_call_ended`; when it lands, its scenarios under S-MODULE-11 must hold `../module-run-held`'s sixteen rules and `a_run_starts_after_its_asking_commit_is_confirmed`. The other three are an app's handler: an agent run holds them only once a result that says the run failed has a path, by a module's no (`work/gaps-module-no`, held for Sesh) or a guarded result.

## Runs

```sh
cargo run --release --offline --locked -- check --size=ask          # the asking commit, one crash
cargo run --release --offline --locked -- check --size=everything   # crash, cancel, removal, deadline and budget at once
cargo run --release --offline --locked -- races
python3 -I plants.py                                                # on a workspace
```
