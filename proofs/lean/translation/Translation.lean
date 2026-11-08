import Translation.Ir
import Translation.Meaning
import Translation.Logic
import Translation.Questions
import Translation.TermsMatchValues
import Translation.Moves
import Translation.SingleRecord
import Translation.StepRule
import Translation.CrossRecord
import Translation.Liveness
import Translation.Main
import Translation.Concrete
import Translation.Billing
import Translation.RealRuns
import Translation.Example

/-!
# The translation from an app to its logic questions, proved in Lean (C-12, decision 51)

This is a spike. It proves its theorem for a small part of the IR, and it does not touch any Rust.

## Reading order

`Ir` is the data, `Meaning` what it means on runs, `Logic` what a question means, `Questions` the
translation. Those four are what a person must read and agree with. `Main` holds the theorem,
`Billing`, `Example` and `RealRuns` a worked app, and `TermsMatchValues` the one idea of the proof.

## What is proven

`valid_questions_mean_the_rule_holds`: for every app and rule in this model, if every question the
translation asks is valid, the rule holds on every run, for any number of records. It covers
single-record rules with a helper fact, cross-record rules over two different records with a helper
fact per side, step rules on every move, first moves included, and liveness rules over a one-hop
outline, on every run on which everything queued ends. A liveness rule with no outline gets no
questions, so it is never proven.

`Example` proves rules of all four kinds on one app and shows a false rule whose question is rightly
invalid. `RealRuns` shows this is not empty: moves commit, a run makes any number of records, a run
exists on which a waiting record arrives, and every rule kind can be false. It also pins `Meaning` on
small runs: declared initial values, due times, armed inputs, outside answers, give-ups, which record a
follow-on moves, and that a refused move leaves everything as it was.

39 planted bugs under `plants/` each break the proof or `RealRuns`. For 19 of them a witness also
proves the main claim false under that bug, so no other proof could exist either. A 40th stays on
the list because it is not caught: see below. The other 20 are bugs in `Meaning` a proof about rules
need not notice, or that would leave it empty, and they break `RealRuns`, which imports no such proof. The
author of the proof wrote these plants, six of them from what a reviewer's audit got through, so they
have had no independent round of their own.
`check.sh` runs all of this, `plants/RESULTS.txt` keeps where each bug broke the proof, and `AXIOMS.txt`
keeps the `#print axioms` output of every main theorem. `checks/49-lean-translation` runs `check.sh` on
every gate run.

## What is assumed

- Lean's kernel and its three standard axioms: `propext`, `Classical.choice` and `Quot.sound`.
- `Meaning` and `Logic` say what they should. Proofs cannot check this, and C-12 names the definition
  of the IR's meaning in the trusted base. `RealRuns` pins `Meaning` on a few runs, by one author's
  reading of SPEC. The plant `same-mistake-on-both-sides` reads `or` as `and` in both the step over
  values and the translation, and everything here still builds. What catches that is comparing
  `Meaning` with the Rust step and Quint, which does not exist yet.
- An accepted proof means `Question.Valid`. S-VERIFY-03 makes the small checker the only judge, and no
  theorem here links `accepted_proof_means_the_claim_holds` (`proofs/lean/checker`) to `Question.Valid`,
  so the main theorem's hypothesis is not yet what admission would establish. Nothing prints a question
  for the checker or a solver, and the two don't range over the same values: `Valid` takes every string
  for a status or a text field, while `crates/temper-step/src/terms.rs` has no text sort and its
  datatypes are closed. So a question could be accepted over a closed status type and not be valid here,
  as `a_question_about_declared_statuses_is_not_valid` shows, and then this theorem would not apply. That
  would be a proof missing, and never a false rule called proven by this theorem. That `Term.eval` agrees
  with SMT-LIB's integers and Booleans is assumed too.
- The kernel runs what the model calls a run: one move at a time, each applied once, under one
  bundle. Its log, fence, dedup and delivery are the kernel models' and the simulator's job.
- For a liveness rule, everything queued ends (`EverythingQueuedEnds`), which says a due timer's time
  does come. S-VERIFY-03 lets a liveness proof assume only what the kernel does by itself, and this
  assumes more than the fairness predicate that landed. `run_is_fair` in
  `crates/temper-step/src/explore.rs` owes no held row and no row behind one, as
  `checks/explorer/src/search_checks.rs` holds: "its release is a person's move". Such a run is fair to
  the explorer and outside this proof, and `a_run_that_stops_with_a_row_queued_does_not_count` states
  the difference. S-EVOLVE-15 puts a quarantined record outside every rule, so that case is not unsound.
  S-EVOLVE-15's default of holding an app is another matter: its timers wait for a release, and nothing
  exempts a rule meanwhile. So a liveness rule proven here says nothing of a run on which an app stays
  held. With no held row the two predicates should agree, and nothing proves that.
- For a liveness rule, a due fire or a give-up that its status and guard allow commits. A move is refused
  here only for those two, so `ending_action_arrives` shows only that a due fire is not refused for
  them. The real kernel can also refuse it for a reached budget or chain bound (S-WORK-09), at the door at
  fire time (S-AUTH-06), or by a run-time rule check (S-VERIFY-06). On such a run the follow-on can be
  over and the record still waiting, unless a declared path moves it on. A refusal whose declared path
  is the outline's give-up action is the step `.giveUp` here. Any other is not a step here, so such a run
  is not one this proof covers. This comes from reading the definitions against SPEC, not from a run.
- The loader's checks: one effect per field, fields of the declared types, status names that exist, a
  first move that sets every field with no declared initial value, and a first move that reads no record.
  A row here gives every field a value, so nothing here refuses any of those.

For a safety rule, runs here are wider than real runs in four ways, which only makes a proof harder: a
move may carry any `now`, time going back included; follow-ons end in any order; any action may be
called by anyone, with any input, since policy is not modeled; and nothing but its status or guard
refuses a move. So a rule that is true only because time moves forward, or because of who may call, is
not provable here. The last of those four is not harmless for a liveness rule, as said above: a liveness
proof here counts on a move going through that a real run could refuse.

## What is not done

- Anything Rust. `temper-step` now has the one step over values (`one_move.rs`, `interpret.rs`), its
  run-time rule checks, solver terms (`terms.rs`) and `run_is_fair`. It has no value side over solver
  terms and `temper-check` has no obligation builder, so there is nothing yet for Verus to prove builds
  these questions. The gate's comparison of `Meaning` with the step on sampled moves can be built now and
  has not been, so nothing notices if `Meaning` and the step drift apart. `Meaning` can run, which
  `the_invoice_opens_and_expires` shows, but nothing calls it from outside, and
  `checks/49-lean-translation` reads no Rust.
- The link from an accepted proof to `Question.Valid`, with statuses over a closed type: see above.
- Held rows, and refusal paths for a fire or a give-up: see above. These are the next slice for liveness.
- The IR as `temper-ir` has it, which is far richer than `Ir`. The differences that matter most:
  - A cross-record rule there is one expression over whole tables, with folds. Here it is only
    "for any two different records", so counts, sums and `exists` have no meaning here yet.
  - A step rule there is one expression over the tables before and after, run on every move of the
    entity group, so it must also read true of records the move left alone. Here it is about the moved
    record: `holds` for one that existed, `ofNewRecord` for one a first move makes.
  - Entity groups: `Target::Child` and `Effect::Spawn` there. A move here writes one record and a guard
    reads only that one, so a cross-record rule provable here must hold however its records combine.
    Most useful cross-record rules need an entity group or a claim, so this is the next slice and the
    one most likely to change `Questions`.
  - A leads-to outline there is a list of states, and a follow-on ends along typed outcome paths, four of
    them. Here an outline names one follow-on, with one action for its fire and one for its give-up.
  - Helper facts and proof steps are lists there, and here each rule has at most one helper per record.
  - Created and updated stamps, and `Field.initial` as a field's own: here a first move's action carries
    the whole row it starts from, so two first moves on one type could differ, which only widens the model.
- Claims and unique keys, policy and principals, doors and module contracts as anything but any
  input, messages to other apps, timer cancel and replace, deletes, deploys and converters.
- S-VERIFY-03's new default, a cross-record rule that holds only when no message between its records
  is in flight: this model has no in-flight state a rule can name.
- Value types beyond Booleans, integers, text, statuses and record ids: time, blobs, lists, sets, maps,
  records and sums. Rules over three or more records.
- Liveness outlines of more than one hop, or whose fire and give-up reach different states.
- Vacuity witnesses, and printing a question for a solver.
- The other direction. An invalid question does not mean a false rule:
  `without_its_helper_the_rule_has_an_invalid_question` shows one that is true.

## A reading to confirm, and a finding

S-IR-04's default says a step rule is checked on every move, with one obligation per move kind, on the
records before and after. It does not say what "before" is on a first move. This model follows what
`crates/temper-step/src/rule_checks.rs` runs: the rule's check runs on a first move too, over tables with
no row for the new record. So every first move gets a question, about the record it makes, and the rule
says what it asks of a new record, `.literal true` for nothing. Two other readings were tried or weighed.
Skipping first moves, this model's first reading, let a rule be proven while a first move broke it, which
a reviewer showed. Reading a first move as a step from a blank record makes `amount_never_changes` false
(0 to 5), and it is not what the step does. Sesh has not been asked.

`left_side_questions_are_enough`: in this model, one side's cross-record questions are already
enough, given the other side's helper fact, since no actor reads another. So dropping a whole side is
sound and no plant can catch it. `crossRecordQuestions` still asks both, as "every move kind preserves
the rule" says. That redundancy is worth revisiting once entity groups are in, as it costs solver work.

## Running it

`LEAN_BIN=<dir with lean and lake> ./check.sh` builds in a scratch copy, so it leaves no `.lake/` here.
Run heavy `lake build`s the same way or from a copy: the tree keeps no ignore file of its own.
-/
