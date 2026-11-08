# Lean proofs of the proof checker's rules

SPEC C-12 and decision 49: Lean proves every rule in the proof language sound, so a proof the rules
accept means the claim holds. The rows are the Rust checker's (`crates/temper-check/src/checker/table.rs`,
in progress on the small checker's own checkout and not on main yet).

The theorem to read is `accepted_proof_means_the_claim_holds`, in `Checker/Proof.lean`. What it says
is true is `Holds`, in `Checker/Meaning.lean`.

## What's proven

Lean's kernel checked all of this, with no `sorry`. `axioms.out` holds `#print axioms` for 174 theorems:
each rests on no more than Lean's three standard axioms, `propext`, `Classical.choice` and `Quot.sound`.

- **Each of the Rust table's 151 rows is sound.** 104 rows are data in the Rust table and are generated
  into `Checker/Rules/Rows.lean` as that same data, each with a theorem `<row>_valid`. `Row.apply_is_sound`
  proves matching and building right once, for all of them. 46 are written by hand beside a theorem
  `<row>_is_sound`. `lemma` is a kind of line. `every_rule_is_sound` gathers the table, and a row with no
  theorem stops it compiling.
- **A proof the rules accept means the claim holds** (`accepted_proof_means_the_claim_holds`). Every
  line carries the assumptions it rests on. The last line must conclude the claim and rest only on the
  assumptions given, so a proof cut short, one proving something else and one adding an assumption are
  all refused. `accepted_refutation_means_the_claim_holds` is the same for the proof of `false` a solver
  writes. A lemma is cited only if its refutation was accepted (`accepted_refutation_is_refuted`).
  `no_accepted_proof_of_false`: the rules can't prove `false` from nothing, over a signature with a model.
- **What the rules lean on**: the sort check is right (`eval_sorted`), and substitution means what it
  should and refuses to capture (`eval_subst`). An equation may only be moved under a binder when the
  assumptions it rests on don't mention the bound variable (`Line.congUnderBinder`).
- **Twelve real cvc5 proofs are accepted**, by the checker running inside Lean's kernel
  (`Replay/<Question>.lean`, each with a theorem `accepted`). Their questions are in `census/questions`:
  counters, grant budgets, statuses, records, sums with a payload, sets, maps, references between record
  types, `exists`, leads-to ranks, and a rule across any number of records.
- **Two of them, said with no model or formula in sight** (`Replay/InPlainWords.lean`):
  `counter_stays_in_bound` over integers, and `unique_owner_for_any_number_of_records` over any type of
  records. Reading those two statements needs no trust in the translator or the question's text.
- **Broken proofs are refused** (`Replay/Refused.lean`): a real proof cut short, with a fact removed,
  with a line swapped for another rule, with an argument edited, with premises swapped, with an
  assumption added, and citing a lemma nobody proved.
- **49 planted bugs each break the proof they should** (`plants/run.py`, results in `plants.out`): a rule
  made wrong, a condition or case dropped, a meaning changed. Each is a real bug, and each must still
  compile as a definition and break the named theorem, so a typo can't pass as a catch. They include
  C-12's plant, a checker that accepts a proof cut short. The same agent wrote these plants and the
  proofs: no other agent has tried them yet, as AGENTS.md asks.

## What's assumed

- **Lean's kernel and those three axioms**, which C-12 names in the trusted base.
- **`Meaning.lean` says what the SMT-LIB text means.** No proof can show that, so a person has to read
  it. It is short. A plant that changes a meaning breaks only the lemma restating it, because a changed
  meaning changes what the claim is. Its choices:
  - A term that isn't well sorted gets a meaningless value, and the checker refuses every formula that
    isn't Bool-sorted, so an accepted formula never reaches one.
  - A witness, which the Rust terms name by the `forall` it refutes, is written `choose x. ¬G`. With no
    witness it, and a field read on the wrong constructor, get one value of the right sort the model
    picks. SMT-LIB allows any, so a claim proved here could not rely on which.
  - A map is keyed by scalars, and may hold anything at a key of the wrong sort, which only adds models.
    A datatype's fields are scalars, so a record can't hold a map here.
- **Every declared sort has a value**, as SMT-LIB says (`Model.someValue`). `quant-unused-vars` needs it.
  A signature with no model would make the theorems empty. cvc5 refuses a datatype with no way to build
  a value, but this checker does not check it.
- **The question is the right question.** `accepts` takes the question's assertions as given. That they
  say what an app's rule says is the translation's proof (decision 51), not this one.

## What's not done

- **No proof that the Rust applies these rules.** That is Verus's part of decision 49. Nor does a gate
  run stored proofs through both.
- **The two tables are one only where the data is.** `Rows.lean` comes from the Rust table's schema rows,
  and `translate/rows_from_table.py` writes it again. The 46 by hand follow the Rust code as read at
  its checkout's `dcedf6b`, and nothing compares them. `check.sh` fails if the generated rows are stale, once
  the Rust table is on main.
- **Where a row here differs from the Rust row**, the Lean side is the narrower one, so a stored proof
  could pass the Rust and fail here, which the gate would report:
  - A binder here takes one variable, and a Rust binder over several is nested. `skolemize`,
    `exists-elim`, `quant-miniscope-and`, `quant-var-elim-eq`, `quant-unused-vars` and `alpha_equiv` work on one
    variable, and `alpha_equiv` only on the outermost binder.
  - `arith_poly_norm` here is linear: a product of two non-constants is one opaque atom, and the Rust
    normal form multiplies them out.
  - The Rust checker refuses a number past `i128`, and there is no limit here. That one is wider.
- **Lemmas between questions.** A cited lemma here shares the citing proof's signature. What a lemma from
  a question with other declarations means isn't modelled, and neither is the question's hash.
- **Only twelve questions.** The census is written by the kinds SPEC names, because no app's questions
  exist yet. A real question may need a rule the Rust table lacks too, and then its proof is refused, never
  accepted wrongly. Nothing here handles `Real`, division, strings or bit-vectors.
- **Lambda.** A question must expand a `define-fun` with parameters before it reaches cvc5, or the proof
  uses `beta-reduce` and `ho_cong`, which have no rows. The census's questions do that by hand.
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
translate/rows_from_table.py <table.rs>   # writes Rows.lean, RuleTable.lean and Axioms.lean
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
| `Checker/Rules/Schema.lean` | rows as data: applying one, and why a valid row is a sound rule |
| `Checker/Rules/Rows.lean` | the rows that are data, each with its theorem, generated |
| `Checker/Rules/` | the rows written by hand, each beside its soundness theorem |
| `Checker/RuleTable.lean` | the table: every row, and `every_rule_is_sound`, generated |
| `Checker/Proof.lean` | lines, the checker, and what accepting a proof means |
| `Replay/` | real cvc5 proofs run through the checker, generated, plus `InPlainWords` and `Refused` |
| `census/` | the questions, cvc5's proofs, and how often each rule is used |
| `plants/run.py` | the planted bugs |
