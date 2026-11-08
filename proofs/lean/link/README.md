# From an accepted proof to a rule that holds

Decision 49 proves the proof checker's rules (`../checker/`) and decision 51 proves the translation
(`../translation/`). Neither said anything of the other: the first ends at formulas holding in models, and
the second starts from `Question.Valid`. This joins them.

- **`printQuestion`** writes a translation's question as what the checker reads (`Link/Print.lean`). A
  variable is a declared constant, Booleans and integers are themselves, and text, statuses and record ids
  are elements of a declared sort, each value a constant. It gives `none` if two things would get one name.
- **`accepted_proof_means_the_question_is_valid`** (`Link/Main.lean`): if the checker accepts a refutation
  of what `printQuestion` wrote, negated, then `Question.Valid`. An assignment of the question's variables
  is a model of that signature, in which the printed term has the question's value (`eval_print`).
- **`accepted_proofs_mean_the_rule_holds`**: with the translation's `valid_questions_mean_the_rule_holds`, if
  the checker accepts a proof of each question it asks of a rule, the rule holds on every run.
- **`Link.Billing.paid_is_never_negative`** (`billing/`, `Link/Billing.lean`): that, for one rule of the
  translation's worked app. The translation asks three questions, and `Link/PrintQuestions.lean` prints each.
  For `pay` and `expire`, cvc5 proves it and `proof-gate translate` writes the proof in the one proof language.
  For `open`, `billing/open.proof` is written by hand in that language, from rows the rule table already has.
  The Rust checker accepts all three, and Lean's kernel runs Lean's checker on each against the question
  itself, so the text between them is not trusted. No `simp` stands in for a solver.
- **cvc5's own proof of `open` is refused, and that gap stays open.** It cites `absorb`, which the rule table
  lacks, and past that an `aci_norm` step on `(= (or .. (and a b) ..) (and a b))` fails its side condition,
  since that rule tries `and` before `or`. So this theorem does not show that the path from solver to checker
  works for every question it asks, and a real app's question may hit the same two gaps. Closing them widens
  the rule table, which is Sesh's call.

`check.sh` builds this in a scratch copy, since the two packages each keep their builds where they are used.
It fails if a stored file is stale, and keeps `#print axioms` for the main theorems in `axioms.out`: Lean's
three standard axioms and no more.

## What's assumed and what's not done

- All that `../checker/README.md` and `../translation/` assume, but for the reader: these proofs are judged
  against the question in Lean.
- That the translation's meaning is the app's. Its model of the IR is small, and the gate compares it with the
  Rust step only on sampled moves (`checks/49-lean-meaning`).
- `printQuestion` does not say two different literals differ. A question that rests on it has no proof, and
  the rule stays unproven. Nothing wrong can be proved this way.
- The questions are quantifier-free, as the translation's are. A cross-record rule's "any other record" is a
  free variable.
- No Rust builds these questions: `temper-check` has no obligation builder. That is Verus's part of decision
  51. The gate doesn't run this, and C-12's row stays not met.
