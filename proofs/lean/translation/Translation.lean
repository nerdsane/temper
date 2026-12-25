import Translation.Ir
import Translation.Meaning
import Translation.Logic
import Translation.Questions
import Translation.Trace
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
outline, on every run on which everything queued ends, however it ends, or is replaced by a later arming of its
timer. A liveness rule with no outline gets no questions, so it is never proven.

A liveness rule here is what `RuleForm::Liveness` is: from any state where `whenever` holds, `eventually`
holds then or later, over whole tables, with no record of its own. The questions are about one record, so
only "there is a record such that" on both sides gets any (`livenessRuleQuestions`). What they prove is
stronger, each such record arrives (`each_record_arrives`), and that gives the rule.

An outline leans on a follow-on, and S-VERIFY-03 says the rule must hold on each way it ends. So what gets
valid questions is a follow-on with an action for each end: a call whose four outcomes all name a path, as
`every_charge_is_answered` shows. A timer and an intent have no paths, as in `temper-ir`, and a timer's
give-up writes no record of the app (S-WORK-03). So a rule resting on one of those alone gets an invalid
question, `the_timer_alone_has_an_invalid_question`, and rightly: `a_timer_that_gives_up_leaves_the_rule_false`.
What it gets instead is `delivery_questions_mean_the_rule_holds_while_nothing_gives_up`, the same proof
asking about delivery alone, with its claim limited to runs with no give-up, as
`every_open_invoice_settles_while_nothing_gives_up` shows. See "Findings" below.

A move that arrives must not stop. Taking one count of milliseconds from another stops the move below zero, as
the Rust step does, in a guard, an effect or any value it fixes for a follow-on, a call's request included. So each
arriving action's question asks that it can't, and `an_arriving_move_that_can_stop_has_an_invalid_question` and
`an_arriving_move_whose_request_can_stop_has_an_invalid_question` show moves that can. Each question about a move
assumes the move goes through, so it asks nothing of one that stops.

A record holds one arming per timer, so a timer armed again replaces its last arming, which never fires (S-WORK-02,
`follow_timers` in `temper-kernel`). A person could keep doing that, and the record would wait for ever on a run on
which everything queued ended or was replaced: `a_timer_armed_again_for_ever_leaves_the_rule_false`. So each move
that arms the outline's timer must take a waiting record to arrival (`rearmingArrives`), and
`a_move_that_arms_the_timer_again_has_an_invalid_question` shows one that does not. Only the weaker theorem can
meet this, since a timer never gets through the main theorem's questions.

`Example` proves rules of all four kinds on one app and shows a false rule whose question is rightly
invalid. `RealRuns` shows this is not empty: moves commit, a run makes any number of records, a run
exists on which a waiting record arrives, and every rule kind can be false. It also pins `Meaning` on
small runs: declared initial values, due times, armed inputs, outside answers, ends by each path, which
record a follow-on moves, and that a refused move leaves everything as it was.

62 planted bugs under `plants/` each break the proof or `RealRuns`. For 24 of them a witness also
proves the main claim false under that bug, so no other proof could exist either. A 63rd stays on
the list because it is not caught: see below. The other 38 are bugs in `Meaning` a proof about rules
need not notice, or that would leave it empty, and they break `RealRuns`, which imports no such proof. The
authors of the proof wrote these plants, many of them from what a reviewer's audit got through, so they
have had no independent round of their own.
`check.sh` runs all of this, `plants/RESULTS.txt` keeps where each bug broke the proof, and `AXIOMS.txt`
keeps the `#print axioms` output of every main theorem. `checks/49-lean-translation` runs `check.sh` on
every run of the checks.

`checks/49-lean-meaning` is decision 51's comparison. Apps in this model's part of the IR, which the Rust
loader admits, and steps on them go through the Rust step and through `Meaning`, and after every step
the two must print the same records, the same queued follow-ons and the same moves that could not run. Twelve
bugs planted in `Meaning` must each make them differ. It compares one move at a time. Of the follow-ons, only a
timer's fire reaches a Rust move so far (`fire_of` in `temper-kernel`), so which move a row's end leads to is the
sample program's reading of SPEC, written once more, and that half compares two readings. So does which row an
arming replaces: `temper-kernel` is not linked, so the sample program writes what `follow_timers` does once more.
What a row holds, a call's request among it, comes from the Rust step. The comparison says nothing of what this
model leaves out, and it samples: a difference no sample reaches stays unseen.

## What is assumed

- Lean's kernel and its three standard axioms: `propext`, `Classical.choice` and `Quot.sound`.
- `Meaning` and `Logic` say what they should. Proofs cannot check this, and C-12 names the definition
  of the IR's meaning in the trusted base. `RealRuns` pins `Meaning` on a few runs, by one author's
  reading of SPEC. The plant `same-mistake-on-both-sides` reads `or` as `and` in both the step over
  values and the translation, and everything here still builds. What catches that is comparing
  `Meaning` with the Rust step, `checks/49-lean-meaning`, which does. Nothing compares it with Quint yet.
- An accepted proof means `Question.Valid`. S-VERIFY-03 makes the small checker the only judge, and no
  theorem here links `accepted_proof_means_the_claim_holds` (`proofs/lean/checker`) to `Question.Valid`,
  so the main theorem's hypothesis is not yet what admission would establish. The question the checker and
  a solver read comes from `crates/temper-check/src/obligation/questions.rs`, and the two don't range over the same values: `Valid` takes every string
  for a status or a text field, while `crates/temper-step/src/terms.rs` has no text sort and its
  datatypes are closed. So a question could be accepted over a closed status type and not be valid here,
  as `a_question_about_declared_statuses_is_not_valid` shows, and then this theorem would not apply. That
  would be a proof missing, and never a false rule called proven by this theorem. That `Term.eval` agrees
  with SMT-LIB's integers and Booleans is assumed too.
- The kernel runs what the model calls a run: one move at a time, each applied once, under one
  bundle. Its log, fence, dedup and delivery are the kernel models' and the simulator's job.
- For a liveness rule, everything queued ends or a later arming of its timer replaces it
  (`EverythingQueuedEnds`), which says a due timer's time does come. S-VERIFY-03 lets a liveness proof assume only what the kernel does by itself, and this
  assumes more than the fairness predicate that landed. `run_is_fair` in
  `crates/temper-step/src/explore.rs` owes no held row and no row behind one, as
  `checks/explorer/src/search_checks.rs` holds: "its release is a person's move". Such a run is fair to
  the explorer and outside this proof, and `a_run_that_stops_with_a_row_queued_does_not_count` states
  the difference. S-EVOLVE-15 puts a quarantined record outside every rule, so that case is not unsound.
  S-EVOLVE-15's default of holding an app is another matter: its timers wait for a release, and nothing
  exempts a rule meanwhile. So a liveness rule proven here says nothing of a run on which an app stays
  held. Both predicates count a replaced arming as over: `run_is_fair` knows a row by the move that delivers it,
  which names its arming, so the next arming is a new row, and `a_replaced_arming_owes_nothing` shows it here.
  With no held row the two predicates should agree, and nothing proves that.
- For a liveness rule, the move a path names commits if its status and guard allow it and nothing it evaluates
  stops on a count below zero. A move is refused here only for those, so `ending_action_arrives` shows only
  that it is not refused for them. The Rust kernel can also refuse it for a reached budget or chain bound
  (S-WORK-09), at the authorizer at fire time (S-AUTH-06), by a run-time rule check or a rule it could not read
  (S-VERIFY-06, `RuleUnreadable`), or because evaluating it passed the step's own limits on an expression's
  depth and a move's work (`StepError::Limit`, which is `Refusal::CouldNotRun` or
  `Refusal::EffectCannotApply`). A fire or an intent refused so writes no record, which is the step `.giveUp` here, and a message or a call refused so takes a
  declared path, which is too. If the move on that path is itself refused so, the follow-on is over and the
  record may still be waiting, and that is no step here, so such a run is not one this proof covers. This comes
  from reading the definitions against SPEC, not from a run. The rest of `StepError` the loader rules out, for
  the part of the IR modeled here, which also comes from reading.
- The loader's checks: one effect per field, fields of the declared types, status names that exist, a
  first move that sets every field with no declared initial value, a first move that reads no record, and no
  literal count below zero. A row here gives every field a value, so nothing here refuses any of those.
  `temper-ir` declares a timer once, with what it fires and its wait, and here each follow-on that arms one says
  them, so two armings of one timer could differ, which only widens the model.
- That a subtraction of counts lowers to `minusCount`. A time and a count are `.int` here, so nothing here tells
  a count from an integer, and an app written with `minus` on a count would not stop. Nothing lowers the IR to
  this model yet. The comparison's samples write each one by hand, in both forms.

For a safety rule, runs here are wider than the kernel's runs in five ways, which only makes a proof harder: a
move may carry any `now`, time going back included; follow-ons end in any order; any action may be
called by anyone, with any input, since policy is not modeled; a stored count or an input may hold a number below
zero, which is a value a question allows and no run reaches; and nothing but its status, its guard or a count
below zero refuses a move. So a rule that is true only because time moves forward, or because of who may call, is
not provable here. The last of those five is not harmless for a liveness rule, as said above: a liveness
proof here counts on a move going through that the kernel could refuse. A rule's own expression reads here as its
value, even where it would stop on a count below zero: the Rust rule check would refuse that move as
`RuleUnreadable`, and this is no claim about that check.

## What is not done

- Verus. `temper-step` now has the one step over values (`one_move.rs`, `interpret.rs`), its run-time rule
  checks, solver terms (`terms.rs`) and `run_is_fair`. It has no value side over solver terms and
  `temper-check` has no obligation builder, so there is nothing yet for Verus to prove builds these questions.
- The reachable-state comparison `core-proofs` asks for, of small instances with the explorer. No Rust step
  implements `ExploreStep` yet, so there is nothing to compare with.
- The link from an accepted proof to `Question.Valid`, with statuses over a closed type: see above.
- Held rows, and the refusal of a move a path names: see above. These are the next slice for liveness.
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
  - A leads-to outline there is a list of states. Here it names one follow-on and the actions that arrive.
  - A liveness rule there is any expression over whole tables. Here it is one "there is" or "every" over
    one record type, and only the first gets questions.
  - An outcome's path is one move here, as in `OutcomePaths`, and SPEC's form is an ordered list: see "Findings".
  - A message's outcome here returns as a later move with a blank input, which means nothing was given. No Rust
    delivers one yet, so that is a reading of S-WORK-05 and S-MODULE-06. The Rust input check has no lenient mode
    (S-IR-06): given nothing, it refuses an action that declares a key as `Missing`, so the blank row is right
    only for an action with no keys, and an app whose message path names any other never takes that path. The
    loader admits such an app, since `check_paths` in `loader_checks.rs` does not read a path action's schema,
    and this model has no input schema to refuse it with. So the comparison's message paths name only actions with
    no keys. A liveness rule can't lean on a message: its outcome is two hops.
  - Helper facts and proof steps are lists there, and here each rule has at most one helper per record.
  - Created and updated stamps, and `Field.initial` as a field's own: here a first move's action carries
    the whole row it starts from, so two first moves on one type could differ, which only widens the model.
- Claims and unique keys, policy and principals, authorizers and module contracts as anything but any
  input, messages to other apps, timer cancel, deletes, deploys and converters. An app that cancels a timer
  can't be written here as it is. `proof-gate export-lean` writes one with the cancel left out, as it leaves out
  any follow-on with no kind here: that keeps every arming and evaluates less, so it lets more moves through,
  and a single-record, step or cross-record rule that holds of it holds of the app. It exports no liveness rule.
- S-VERIFY-03's new default, a cross-record rule that holds only when no message between its records
  is in flight: this model has no in-flight state a rule can name.
- Value types beyond Booleans, integers, text, statuses and record ids: time, blobs, lists, sets, maps,
  records and sums. Rules over three or more records.
- Liveness outlines of more than one hop.
- Vacuity witnesses. Printing a question for a solver is `crates/temper-check/src/obligation/questions.rs`, which says
  where it differs from `Questions`: one question per rule, closed sums, and tables as functions of an id.
- The other direction. An invalid question does not mean a false rule:
  `without_its_helper_the_rule_has_an_invalid_question` shows one that is true.

## Findings, and a reading to confirm

Here the Rust is behind SPEC, and this model follows the Rust. S-MODULE-06 has each outcome map to an ordered list
of candidate moves, the kernel taking the first whose guard holds, and S-WORK-05 puts a message's outcome in that
form. `OutcomePaths` in `temper-ir` holds one `Option<Name>` per outcome, and `check_paths` in `loader_checks.rs`,
`read_paths` in `temper-quint` and a commit's encoding in `temper-kernel` all read it so, which leaves an app no way
to write a second candidate. This comes from reading, and no sample can show it, since the IR can't hold one. A list
of at most one behaves as SPEC says: its move is taken if its guard holds, and otherwise nothing moves. So on this
the model and the IR say the same. When the IR takes a list, `OutcomePaths.on`, `Queued.delivery` and
`returnedOutcome` take the first candidate that goes through, and `endingArrives` asks that one of an outcome's
candidates does, which is one more form of question. The units `messages-between-actors` and `module-answers` hold
S-WORK-05 and S-MODULE-06, so the change to the IR belongs with them. It is not made here.

A rule resting on a timer alone can't be proven under SPEC as written, and that is the model following
SPEC and not a limit of it. S-VERIFY-03 says a liveness rule must hold on each kernel path, a timer's give-up
among them. SPEC's default for S-WORK-03 and `prep/SETTLED.md:436` say a give-up writes no record of the app,
and `Timer` declares no path. So on the run where the runtime gives up, the record is still waiting and
nothing is owed. Yet of the corpus's 42 `LeadsTo` rules, 8 name a call's or a module's end and most of the rest
name timers as what carries them, and S-VERIFY-03's planted defect treats an expiry timer as the difference
from a person acting. S-WORK-03's status
leaves how a give-up closes with Sesh. Giving a timer a give-up action in the IR, or counting these rules as
proven by the weaker theorem, would each change what SPEC promises, so neither is done here. If Sesh decides
a rule may rest on a timer with the give-up named in its basis, the theorem for that is already here, and it asks
that no move can put that timer off while the record waits.

The corpus's `LeadsTo` says a record whose status is in `from` reaches one in `to`, so it is per record.
`RuleForm::Liveness` is per state and names no record. Its nearest form, "there is a record such that" on both
sides, says less, and nothing lowers one to the other yet.

The explorer has no edge for a timer's or an intent's give-up: `offered_moves` offers a row's delivery and
nothing else. This model has the step `.giveUp`. They stay that way, because a proof must hold on that path and
a search gives no verdict (S-VERIFY-03), so only the proof needs it. Every run the explorer reports is then a
run here. A timer's give-up writes no record, so it reaches no records the explorer doesn't, and a safety
result is not missing a state for it. An intent's can, by letting a later row of its lane go without it, and
there the proof covers what the search misses. A liveness rule false only on a give-up gets no run from the
search, so it is refused as true but not yet proven and not as false with a run. That is the wrong one of
S-VERIFY-03's three reasons and never a false proven. Giving it the right reason would take a second move on
`PendingRow`, a place for it in the coverage report and more states for every timer. An end that takes a
declared path is another matter: that is a move of the step, and when the Rust step implements `ExploreStep` it
must offer one, as `Taken::refuse_send` already does for a refused send. The reachable-state comparison that
`core-proofs` asks for has to compare the explorer with this model's runs with no timer or intent given up.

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
