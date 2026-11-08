# Lean proofs of the proof checker's rules

SPEC C-12 and decision 49: Lean proves every rule in the proof language sound, so a proof the rules
accept means the claim holds. This is that proof's first slice, for the rules cvc5's proofs of our
kinds of questions use.

The theorem to read is `accepted_proof_means_the_claim_holds`, in `Checker/Proof.lean`. What it says
is true is `Holds`, in `Checker/Meaning.lean`.

## What's proven

Lean's kernel checked all of this, with no `sorry`. `axioms.out` holds `#print axioms` for 91 theorems:
each rests on no more than Lean's three standard axioms, `propext`, `Classical.choice` and `Quot.sound`.

- **Each of the 69 rules in the table is sound** (`<rule>_is_sound`, gathered in `every_rule_is_sound`).
  If its premises are true in a model, its conclusion is true there. A row with no theorem stops the
  table compiling.
- **A proof the rules accept means the claim holds** (`accepted_proof_means_the_claim_holds`). Every
  line carries the assumptions it rests on. The last line must conclude the claim and rest only on the
  assumptions given, so a proof cut short, one proving something else and one adding an assumption are
  all refused. `accepted_refutation_means_the_claim_holds` is the same for the proof of `false` a solver
  writes. `no_accepted_proof_of_false`: the rules can't prove `false` from nothing, over a signature
  with a model.
- **What the rules lean on**: the sort check is right (`eval_sorted`), and substitution means what it
  should and refuses to capture (`eval_subst`). A bound variable may only be rewritten under when the
  assumptions don't mention it (`Line.congUnderBinder`).
- **Twelve real cvc5 proofs are accepted**, by the checker running inside Lean's kernel
  (`Replay/<Question>.lean`, each with a theorem `accepted`). Their questions are in `census/questions`:
  counters, grant budgets, statuses, records, sums with a payload, sets, maps, references between record
  types, `exists`, leads-to ranks, and a rule across any number of records.
- **Two of them, said with no model or formula in sight** (`Replay/InPlainWords.lean`):
  `counter_stays_in_bound` over integers, and `unique_owner_for_any_number_of_records` over any type of
  records. Reading those two statements needs no trust in the translator or the question's text.
- **Broken proofs are refused** (`Replay/Refused.lean`): a real proof cut short, with a fact removed,
  with a line swapped for another rule, with an argument edited, with premises swapped, and with an
  assumption added.
- **41 planted bugs each break the proof they should** (`plants/run.py`, results in `plants.out`): a rule
  made wrong, a condition or case dropped, a meaning changed. Each is a real bug, and each must still
  compile as a definition and break the named theorem, so a typo can't pass as a catch. They include
  C-12's plant, a checker that accepts a proof cut short. I wrote these plants and the proofs: no other
  agent has tried them yet, as AGENTS.md asks.

## What's assumed

- **Lean's kernel and those three axioms**, which C-12 names in the trusted base.
- **`Meaning.lean` says what the SMT-LIB text means.** No proof can show that, so a person has to read
  it. It is short. Its choices:
  - A term that isn't well sorted gets a meaningless value, and the checker refuses every formula that
    isn't Bool-sorted, so an accepted formula never reaches one.
  - A skolem constant is written `choose x. ¬G`, as a term. With no witness it, and a field read on the
    wrong constructor, get one value of the right sort the model picks. SMT-LIB allows any, so a claim
    proved here could not rely on which.
  - A map is keyed by scalars, and may hold anything at a key of the wrong sort, which only adds models.
    A datatype's fields are scalars, so a record can't hold a map here.
- **Every declared sort has a value**, as SMT-LIB says (`Model.someValue`). A signature with no model
  would make the theorems empty. cvc5 refuses a datatype with no way to build a value, but this checker
  does not check it.
- **The question is the right question.** `accepts` takes the question's assertions as given. That they
  say what an app's rule says is the translation's proof (decision 51), not this one.

## What's not done

- **The table here is not yet the Rust checker's table.** Decision 49 wants both from one table, and
  nothing generates either yet. This one has cvc5's names, so the rows line up by name, and its line
  forms answer to `assume`, `suppose`, `step` and `discharge`. The Rust table is larger, and its rows
  this table lacks have no Lean proof. A row this one has can differ from the Rust row of that name.
- **No proof that the Rust applies these rules.** That is Verus's part of decision 49. Nor does a gate
  run stored proofs through both.
- **Only the rules the census needed.** The census is twelve questions I wrote by the kinds SPEC names,
  because no app's questions exist yet. A real question may need a rule this table lacks, and then its
  proof is refused, never accepted wrongly. Nothing here handles `Real`, division, strings or bit-vectors.
- **Lambda.** A question must expand a `define-fun` with parameters before it reaches cvc5, or the proof
  uses `beta-reduce` and `ho_cong`, which have no rows. The census's questions do that by hand.
- **Lemmas.** The language has no line that cites another proof, so S-VERIFY-03's stored lemmas aren't
  modelled.
- **The gate doesn't run these.** `check.sh` does, by hand. No `covers` line claims C-12, and its row stays
  not met.

## Running it

Lean 4.34.0, pinned in `lean-toolchain`. `LEAN_BIN` is the directory holding `lean` and `lake`, if they
aren't on `PATH`.

```sh
LEAN_BIN=... ./check.sh             # builds everything, writes axioms.out (about a minute)
LEAN_BIN=... plants/run.py          # runs the plants, writes plants.out (about a minute)
CVC5=... census/run.sh              # asks cvc5 again, writes census/proofs and census/rules-used.txt
translate/regenerate.sh             # writes Replay/ from census/proofs; check.sh fails if it's stale
```

`check.sh` runs Lean in the same memory-limited scope the gate's checks use, since `temper-v2` has no
command for it. `translate/cpc_to_lean.py` is untrusted, as every translator is: a wrong translation can
only be refused.

## Where things are

| | |
|---|---|
| `Checker/Syntax.lean` | terms, sorts and what a question declares |
| `Checker/Meaning.lean` | what a term means, and `Holds` |
| `Checker/Sorts.lean` | the sort check, proved right |
| `Checker/Substitution.lean` | free variables and substitution |
| `Checker/Rules/` | the rules, each beside its soundness theorem |
| `Checker/RuleTable.lean` | the table: all the rows, and `every_rule_is_sound` |
| `Checker/Proof.lean` | lines, the checker, and what accepting a proof means |
| `Replay/` | real cvc5 proofs run through the checker, generated, plus `InPlainWords` and `Refused` |
| `census/` | the questions, cvc5's proofs, and how often each rule is used |
| `plants/run.py` | the planted bugs |
