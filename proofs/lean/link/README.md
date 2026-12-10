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
- **`distinctLiterals_hold`** and **`accepted_proofs_with_distinct_mean_the_rule_holds`** (`Link/Main.lean`):
  distinct `Text`, `Status` and `RecordId` literals map to distinct values in `modelOf`, so pairwise
  disequalities among distinct literals hold in every model and can be assumed when checking proofs. Text
  literals use an injective hex encoding (`text.x...`) so arbitrary strings stay valid SMT-LIB symbols.
- **`Link.Billing.paid_is_never_negative`** (`billing/`, `Link/Billing.lean`): that, for one rule of the
  translation's worked app. The translation asks three questions, and `Link/PrintQuestions.lean` prints each.
  cvc5 proves all three (`open`, `pay`, `expire`), `proof-gate translate` writes each proof in the one proof
  language, the Rust checker accepts all three, and Lean's kernel runs Lean's checker on each against the
  question itself, so the text between them is not trusted. No `simp` stands in for a solver.
- **Automatic per-app certificates (`proof-gate export-lean`)**: lowers any Temper `.qnt` app in the
  supported `Translation.Ir` fragment (single-record and step rules, with untrusted inductive helper
  synthesis when needed), runs cvc5 + Temper's fast Rust checker, and emits a standalone Lean 4 certificate
  checked by Lean's kernel via `accepted_proofs_with_distinct_mean_the_rule_holds`.

`check.sh` builds this in a scratch copy, since the two packages each keep their builds where they are used.
It fails if a stored file is stale, and keeps `#print axioms` for the main theorems in `axioms.out`: Lean's
three standard axioms and no more.

## What's assumed and what's not done

- All that `../checker/README.md` and `../translation/` assume, but for the reader: these proofs are judged
  against the question in Lean.
- That the translation's meaning is the app's. Its model of the IR is small, and the checks compare it with the
  Rust step only on sampled moves (`checks/49-lean-meaning`).
- The questions are quantifier-free, as the translation's are. A cross-record rule's "any other record" is a
  free variable.
- `temper-check` now has an obligation builder (`crates/temper-check/src/obligation/`), and `proof-gate export-lean`
  automatically exports supported Temper `.qnt` apps to Lean certificates checked by Lean's kernel; tying the
  full Rust obligation builder directly to `Translation.questionsFor` remains open work.
