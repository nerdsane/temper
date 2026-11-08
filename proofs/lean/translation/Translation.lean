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
fact per side, step rules, and liveness rules over a one-hop outline, on every fair run. A liveness
rule with no outline gets no questions, so it is never proven.

`Example` proves rules of all four kinds on one app and shows a false rule whose question is rightly
invalid. `RealRuns` shows this is not empty: moves commit, a run makes any number of records, and a fair
run exists on which a waiting record arrives.

18 planted bugs under `plants/` each break the proof or `RealRuns`. For 16 of them a witness also
proves the main claim false under that bug, so no other proof could exist either. A 19th stays on
the list because it is not caught: see below. The author of the proof wrote all of them, so they have
had no independent round. `check.sh` runs all of this, `plants/RESULTS.txt` keeps where each bug broke
the proof, and `AXIOMS.txt` keeps the `#print axioms` output of every main theorem.

## What is assumed

- Lean's kernel and its three standard axioms: `propext`, `Classical.choice` and `Quot.sound`.
- `Meaning` and `Logic` say what they should. Proofs cannot check this, and C-12 names the definition
  of the IR's meaning in the trusted base. The plant `same-mistake-on-both-sides` reads `or` as `and`
  in both the step over values and the translation, and everything here still builds. What catches
  that is comparing `Meaning` with the Rust step and Quint, which does not exist yet.
- A solver's answer means `Question.Valid`. Nothing here prints a question for a solver, so that
  `Term.eval` agrees with SMT-LIB's integers and Booleans is assumed.
- The kernel runs what the model calls a run: one move at a time, each applied once, under one
  bundle. Its log, fence, dedup and delivery are the kernel models' and the simulator's job.
- Everything queued ends: the fairness predicate, which says a due timer's time does come.
- The loader's checks: one effect per field, fields of the declared types, and status names that
  exist. A row here gives every field a value, so nothing here refuses an undeclared field.

Runs here are wider than real runs in three ways, which only makes a proof harder: a move may carry
any `now`, time going back included; follow-ons end in any order; and any action may be called by
anyone, with any input, since policy is not modeled. So a rule that is true only because time moves
forward, or because of who may call, is not provable here.

## What is not done

- Anything Rust. `temper-step` is still empty and `temper-check` has no obligation builder, so there
  is nothing yet for Verus to prove builds these questions, and nothing for the gate to compare
  `Meaning` with on sampled moves. `Meaning` can run, which `the_invoice_opens_and_expires` shows, but
  nothing calls it from outside.
- The IR as `temper-ir` has it, which is far richer than `Ir`. The differences that matter most:
  - A cross-record rule there is one expression over whole tables, with folds. Here it is only
    "for any two different records", so counts, sums and `exists` have no meaning here yet.
  - Entity groups: `Target::Child` and `Effect::Spawn` there. A move here writes one record and a guard
    reads only that one, so a cross-record rule provable here must hold however its records combine.
    Most useful cross-record rules need an entity group or a claim, so this is the next slice and the
    one most likely to change `Questions`.
  - A leads-to outline there is a list of states, and a follow-on ends along typed outcome paths. Here
    an outline names one follow-on, with one action for its fire and one for its give-up.
  - Helper facts and proof steps are lists there, and here each rule has at most one helper per record.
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

A step rule says nothing of a first move, since no record exists before it. S-IR-04's default does
not say, so this is this model's reading.

`left_side_questions_are_enough`: in this model, one side's cross-record questions are already
enough, given the other side's helper fact, since no actor reads another. So dropping a whole side is
sound and no plant can catch it. `crossRecordQuestions` still asks both, as "every move kind preserves
the rule" says. That redundancy is worth revisiting once entity groups are in, as it costs solver work.

## Running it

`LEAN_BIN=<dir with lean and lake> ./check.sh` builds in a scratch copy, so it leaves no `.lake/` here.
Run heavy `lake build`s the same way or from a copy: the tree keeps no ignore file of its own.
-/
