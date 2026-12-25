# Lean proofs of the proof checker's rules

SPEC C-12 and decision 49: Lean proves every rule in the proof language sound, so a proof the rules
accept means the claim holds. The rows are the Rust checker's, `crates/temper-check/src/checker/table.rs`,
and the proofs are in its language: Lean reads the same text the Rust checker reads.

The theorem to read is `accepted_proof_means_the_claim_holds`, in `Checker/Proof.lean`. What it says is
true is `Holds`, in `Checker/Meaning.lean`. What links it to the translation's proof is in `../link/`.

## What's proven

Lean's kernel checked all of this, with no `sorry`. `axioms.out` holds `#print axioms` for each main
theorem: each rests on no more than Lean's three standard axioms, `propext`, `Classical.choice` and
`Quot.sound`. A theorem here is about Lean's checker. What holds the Rust checker to Lean's is in two parts:
what Verus has proved so far, listed under "What Verus proves of the Rust", and past that, the comparison
below, as far as it reaches.

- **Every rule as Lean states it is sound.** Of the Rust table's 155 rows, 105 are data there and are
  generated into `Checker/Rules/Rows.lean` as that same data, each with a theorem `<row>_valid`.
  `Row.apply_is_sound` proves matching and building right once, for all of them. 49 are written by hand,
  each beside a theorem `<row>_is_sound`: 41 as ports of what `apply.rs` and `arith.rs` do (the polynomial
  normal form with its non-linear products, `evaluate` with `xor`, `(* c d 1)`, and binders over any
  number of variables), and 8 that are data in the Rust but whose variable spreads into a list, in
  `Lists.lean`. `lemma` is a kind of command. cvc5's `chain_resolution`, `factoring`, `absorb`, `not_or_elim`, `not_and` and
  `cnf_or_pos` are no rows: the translation writes each in these rows, and the checker judges what it wrote. `every_rule_is_sound` gathers the table, and a row
  with no theorem stops it compiling. That a by-hand row says what the Rust code does is proved of `lean.rs`,
  which says what this does as far as reading the two can tell: see "What Verus proves of the Rust".
- **A proof the checker accepts means the claim holds** (`accepted_proof_means_the_claim_holds`,
  `accepted_proof_refutes_the_facts`). `checkCommand` does what `Run` in `mod.rs` does: `assume` only a
  fact, `suppose` and `discharge` with a stack of scopes, whose steps can't be named once it closes, and
  `cong` under a quantifier only if no open scope mentions its variables, and a proof must end on `false`
  outside any scope. So a proof cut short, one proving something else and one adding an assumption are all
  refused. A cited lemma's refutation must already have been accepted.
- **A signature Lean's checker takes has a model** (`Signature.model_exists`,
  `accepted_signature_has_a_model`, `no_accepted_proof_of_false`). That is a model of the declarations, not of
  a question's facts, which have none once a proof of them is accepted. Lean's checker refuses a signature
  with no model (`isQuestion`), so no theorem about Lean's checker is empty. A record holding a map has one
  (`record_holding_a_map_has_a_model`). A datatype with no finite value has none, and every proof over one is
  refused (`datatype_with_no_finite_value_has_no_model`, `datatype_with_no_finite_value_is_refused`). None of
  this is about the Rust checker: the next point is.
- **The Rust reader takes no signature Lean can't say.** That is proved with Verus (`says_it_as_lean_can`, under "What
  Verus proves of the Rust"), and `both/signatures.txt`, where 293 sets of declarations go through both, and the corpus
  hold the two to it where they reach. It refuses what cvc5 and Z3 refuse of a datatype: a constructor or selector said
  twice, and no finite value. It refuses a map keyed by a map or by a datatype holding one, which Lean's `Value` can't
  hold and no rule of an app needs, though Z3 reads most of them. `Signature` holds a field by its position, so it can't
  say that a selector reads two fields: that is what let the Rust checker accept a proof of false from no facts.
  `translate/proof_to_lean.py` refuses that shape, and the plant `dt-inst-reads-the-first-field-twice` shows
  the rule made to read that way is not sound. A lemma's question is read through the same declarations, so
  a bad signature in a lemma is refused too (the manifest's `lemma-refused` row), and a clean question can't
  reach one by citing it.
- **False rows don't pass** (`Checker/Witnesses.lean`). Each of these proves `Sound` over models too few,
  and each is shown not sound, so a change to the meaning that lets one back breaks a theorem:
  - `readsAlike_is_not_sound`: some other map reads as this one at every key. Maps are extensional
    (`maps_that_read_alike_are_one_map`).
  - `sameWrongRead_is_not_sound`: `(f x) = (f y)` from `not (is A x)` and `not (is A y)`. A read on the
    wrong constructor is chosen per value read.
  - `neverBuiltByB_is_not_sound`: `not (is b x)` for a constructor `b` holding a map.
  - `everyFunctionIsAnArray_is_not_sound`: some map holds each key at itself. A model may have fewer
    arrays than there are functions, as ArraysEx allows and cvc5 and Z3 won't rule out.
- **What the rules lean on**: the sort check is right (`eval_sorted`), substitution of many variables at
  once means what it should and refuses to capture (`eval_subst`), renaming bound variables keeps a term's
  value (`eval_renamed`), and the normal form keeps it (`normalForm_value`).
- **Stored proofs have gone through both checkers** (`translate/both.py`, results in `both.out`).
  Admission's translator wrote cvc5's proofs into the one proof language, kept in `stored/`, and Lean's kernel
  runs Lean's checker on them, on the very text the Rust checker reads:
  - 31 solver proofs and 5 agent's proofs, all the manifest accepts, are accepted by both (`Replay/`).
  - 152 hand-written refused proofs are refused by both (`Replay/RefusedCorpus.lean`), each at the same
    command, but for what "Where the two differ" lists. Of a question it can't read, Lean's side is the
    reader's refusal.
  - 3 proofs citing an accepted lemma the Rust checker must not hold, under declarations they can't share or as
    another checker's, are refused by it. Lean's reader refuses the first kind too and doesn't model the second.
  - 584 cases in `both/steps.txt` hold rows' edges: every shape a review of these proofs found the two treat
    differently, and shapes that a plant in the Rust would otherwise slip past. Each is marked and goes through
    both. They hold no row's whole behaviour: `plants/rust.py` plants 170 bugs in the Rust, each caught by
    a case or a stored proof, and a bug it doesn't list may still go unseen.
  - 8 whole proofs on a question with no model (`both/whole.txt`), so that a proof reaching `false` is
    seen with a scope open and cut short.
- **A broken proof is refused** (`Replay/Refused.lean`): an accepted proof cut short, with a fact removed, with a
  step edited, with premises swapped, and citing a lemma nobody proved.
- **Two of them, said with no model or formula in sight** (`Replay/InPlainWords.lean`):
  `counter_stays_in_bound` over integers, and `unique_owner_for_any_number_of_records` over any type of
  records. Reading those two statements needs no trust in the reader or the question's text.
- **Accepted proofs mean a rule holds** (`../link/`, which has its own `check.sh`).
  `accepted_proofs_mean_the_rule_holds` joins this proof to the translation's: if the translation asks
  questions of a rule and the checker accepts a proof of each, the rule holds on every run.
  `Link.Billing.paid_is_never_negative` does it for one concrete rule: the translation's three questions,
  printed, two proved by cvc5 and one by hand, from when the checker refused cvc5's proof of `open`
  (`../link/README.md`), and all three accepted by both checkers.
- **Planted bugs each break what they should** (`plants/run.py`, results in `plants.out`): a rule made
  wrong, a condition or case dropped, a meaning changed. Each must still compile as a definition and break
  the named theorem, so a typo can't pass as a catch. They include C-12's plant, a checker that accepts a
  proof cut short. Those naming `Replay.Steps` change what a rule accepts without making it false, which no
  soundness proof can catch, so they must break the agreement with the Rust checker instead. The same agent
  wrote these plants and the proofs: no other agent has tried them yet, as AGENTS.md asks. `plants/rust.py`
  plants bugs in the Rust the same way (`plants_rust.out`): the first 102 are the independent check's, and
  the agent that wrote the cases wrote the rest. With `--gate` it holds them to what `checks/43-small-checker`
  runs, with no Lean (`plants_gate.out`), along with what only that check reads, from an audit of it.

## What Verus proves of the Rust

`checks/49-core-proofs` proves each function named here, as the release build compiles it, against a Verus
specification that says what Lean says. A Verus specification that mirrors Lean is compared by reading, line by
line, and `checks/core-proofs/mirror.py` only makes sure that reading happens. `crates/temper-check/src/checker/lean.rs` holds the mirror of
`Checker/Proof.lean` and `Checker/Rules/`, under the same names, and `crates/temper-step/src/terms.rs` holds the
mirror of `Checker/Syntax.lean` and `Checker/Sorts.lean`. What a mirror says is pinned in
`checks/core-proofs/promises.txt`, so changing one needs a new pin.

Every promise runs one way: what the Rust accepts, Lean's checker accepts. A refusal promises nothing, so
each limit "Where the two differ" lists is no gap in these proofs.

**The arena, `terms.rs`.** Each `TermId` stands for a tree `Tm`, Lean's `Term`, and `Terms::well` holds of every
arena these functions leave: the tree is what the node's parts make, its sort is what `sortOf` says, its free
variables are what `freeVars` says, sorted, and two ids are one exactly when their trees are. Proved: `node`,
`sort_of`, `free_vars`, `is_free_in`, `op_args`, `eq_sides`, `negated`, `symbol`, `constructors_of`, `sort_node`,
`truth`, `int`, `op`, `not`, `equals`, `call`, `is_built_by`, `quantified`, `purified`, `witness`, and all they use.
That rests on `keys_are_lawful`, which `docs/TRUSTED-BASE.md` lists under rustc.

`substitute` does what `Term.subst` does, with what a `Subst` holds as a map from each variable it names, which
is all a rule can make of one: each it builds is over a binder's distinct variables.

Proved too: what declares, `name`, `known_name`, `sort`, `named_sort`, `declare_sort`, `declare_function`,
`declare_datatype`, `array_sort`, `datatype_sort`, and `var`, so `well` holds of an arena a question is read into, and
each promise below holds of it.

**The reader, `text.rs`.** Every function under `read_question` and `read_sexps` ends, stays in its bounds and can't
panic, on any text. What it takes is stated, layer by layer, and `read_question_by` promises each of a text it takes:

- *The S-expressions.* `read_sexps_by` takes exactly what the spec function `all_at` takes and reads what it reads, byte
  for byte, and it cuts each word with `str::split_at` on an edge `str::is_char_boundary` says it is, which `vstd` states.
  `whitespace_width` is Unicode's `White_Space` in UTF-8, as a reader can check against `vstd`'s `is_white_space`. A
  question holds only a space, a tab and a line's end.
- *The words and commands* (`is_a_question`). The text is `plain_text`, every word `plain_word`, and each command one of
  the five `reads_as_command` says, whose sorts and terms are what `reads_as_sort` and `reads_as_term` say. A sort's name
  is no `refused_sort_name`, a function's no `reserved_word`, and a constructor's or selector's no
  `refused_datatype_name`. No name of a sort or a function is said twice, and a datatype says each of its constructors
  and selectors once (`says_each_name_once_as_read`), so no selector is read twice. Each refusal function here says
  exactly what it refuses, and these go both ways at the top: a text outside this grammar is refused, and a text inside it
  is refused only for what only the arena knows, which `read_question_by` promises: `arena_refusal`, a limit, a map keyed
  by what holds a map, a datatype with no value or a declaration that clashes with one a lemma's question held, or
  `blames_command`, a word that names nothing or a part of a term, on what its own parts say, that has no sort by
  `sort_of`.
- *What each fact says* (`are_the_facts_of`). `read_question_by`'s facts are the question's `assert`s, one for each and
  in their order, and each is the tree `says_term` says of its text, as Lean's `Term` has it: an operator's word is that
  operator, `(- 5)` is the number, a word is `true`, `false`, a number, then what the innermost binder of its name binds
  it to, then the constant of that name, and a sort is what `says_ty` says, as Lean's `Ty` has it. So no reading of
  `(and a b)` as anything but `and` over what `a` and `b` say can pass. `TermReader::read`, which reads a proof's terms,
  promises the same `says_term` of each, with a proof's own forms (`var`, `purify`, `witness`, `is`) and what its `let`
  commands named, for what calls it to hold to.
- *What names it.* Its `canonical` is `canonical_text` of what the grammar read and of nothing else, so blank space and
  comments can't change it. `read_question` hashes that, with `hash.rs`, which no proof here reads.
- *What it means to Lean.* The arena it leaves is `ready`, each fact is a formula by Lean's `sortOf`
  (`is_a_formula`), and it `says_only_what_lean_can`: `Terms::signature` is what the arena declares as `Signature` says
  it, and it is `well_formed`, as Lean's checker asks of a signature with a model. `Signature` in `terms.rs` is
  `Checker/Syntax.lean`'s, line for line, under the same names, down to `List.lookup` and `Nat.repeat`. Each selector
  reads the one field at its own place (`each_selector_reads_one_field`), which `Signature` can't say. What `sorts`,
  `symbolOf` and `ctorsOf` hold of each thing a question declares is what its text says (`holds_what_it_says`), and past
  the arena it was read into they hold nothing else (`holds_nothing_they_dont_say`).

Those are claims about this code and that grammar. No proof can say that cvc5 and Z3 read the grammar's language as this
reader does, since neither is modelled. That stays differential testing, over a language kept small enough to test: it
is what "The Rust reader reads a question as cvc5 and Z3 do" below rests on.

**A run, `Judge` in `judge.rs`.** Each of these does what `checkCommand` does in that case, on Lean's state, which a
ghost field holds beside the run's (`Judge::mirrors`), each step's name standing for its number:

| Rust | Lean | proved |
|---|---|---|
| `Judge::take_fact` | `.assume f`: only a fact | yes |
| `Judge::suppose` | `.suppose f`: a Bool-sorted term, opening a frame with its one line | yes |
| `Judge::discharge` | `.discharge premise`: the premise visible, the implication Bool-sorted, its frame gone | yes |
| `Judge::conclude` | `State.conclude`, what ends `.step` and `.lemma` | yes |
| `Judge::premise` | `State.visible` | yes |
| `Judge::earned` | how `accepts` asks a run to end: no scope open, on `false` | yes |

So a step's name can't be named once its scope closes, and a proof that doesn't end on `false` outside any scope
earns no token.

**A whole proof, `Run` and `run_proof` in `mod.rs`.** `Run` reads each command and calls those, and `ledger.rs` keeps
what has run as Lean's `runCommands` has it. `run_proof` promises, of a proof it takes:

- the question's text is in the reader's grammar, and the proof's first line names the hash the world gave for it;
- its facts are the terms that text says (`are_the_facts_of`), and each is plain as `isPlainFact` asks (`plain.rs`);
- `lean::accepts` holds of the signature and lemmas the run ended with, its facts and the commands it ran, as Lean's
  `accepts` has them, and that signature is one Lean takes and its facts are Bool-sorted under it, which with the last
  is what `isQuestion` asks;
- every step is a row of the table it was given, as that row's text reads (`each_rule_is_a_row`), and every lemma known
  is one it was told counts.

`check_by` calls it with `RULES`.

| Rust | Lean | proved |
|---|---|---|
| `Run::term` | a term a command names, which `.read` asks to exist | yes |
| `Run::argument`, `Run::arguments` | `args`, with `argumentExists` | yes |
| `Run::hold_lemma` | adding to `known`: only what `Outside::accepted` said counts | yes, as below |
| `Run::rule_conclusion` | `premisesOf`, then `stepConclusion` | yes |
| `Run::step`, `Run::step_stating`, `Run::conclude_step` | `.step` with `checkedConclusion` | yes |
| `Run::fact_command`, `Run::suppose_command`, `Run::discharge_command` | `.assume`, `.suppose`, `.discharge` | yes |
| `Run::three_words`, `Run::command` | reading one command, which Lean is handed already read | yes |
| `row_among` | the row of a name, which is one of the rows given | yes |
| `run_proof` | `accepts` and `isQuestion` on what was read | yes |
| `accept_by` | none: it makes the `Acceptance`, of a question `run_proof` accepted, holding its text as read, and that counts as a lemma for the hash the proof names and that text, under this checker | yes |
| `check_by`, `check_within`, `check_traced`, `check` | none: one call each | no: they name SHA-256, `RULES` and `RECURSION`, which Verus doesn't read |
| `GivenLemmas`, as `Outside` | none: what a stored lemma is | yes, as below |

A lemma's refutation must have been accepted, and that goes as far as this. `hold_lemma` proves a lemma enters `known`
only when `Outside::accepted` said so, and `run_proof` promises that of each. `GivenLemmas::accepted` is proved to say so
only of a lemma the hash names, whose question as read has the hash its `Acceptance` names and is the text it holds,
under this checker. What
SHA-256 computes and which checker this is come through `Hashing`, which takes each to be a function of what it reads,
and no proof ties a hash to the facts it was taken from, which is what a hash is for. An `Acceptance`'s fields are
private, so only `accept_by` makes one, and `proof-gate judge-as-another-checker` holds the rest. So nothing in Verus
says the lemmas in `known` are refuted, which is what Lean's `hknown` asks.

Lean has one signature and one `known` for a whole run, each whole before it starts. A run here reads a lemma's question
when a step first cites it, and may add a map's sort when it reads a term. `grows.rs` proves that changes nothing: a
command that checks under a signature checks the same under one grown from it, rule by rule, and `is_key_grows` in
`terms.rs` shows a key stays a key. So what `accepts` holds of is the signature the run ended with, as Lean has it.
Lean's `.lemma` is a step of the row `lemma` here, cited by hash where Lean has a place in `known`, and a `let` is no
command in `lean::Command` because a number is the proof's own: both are compared by reading.

**What a planted bug shows of all this.** `plants/verus.py` hands each plant of `plants/rust.py` in the code Verus
reads to Verus instead of to the cases. `plants_verus.out` is what it found: of 97, 91 fail their proof, and
`stated-ignored` no longer builds under Verus since its proof names what it took out. Five pass, each for a reason
a proof of one direction has: three edit a row's text in the table, which a run takes as given and `check.sh` holds to
Lean through `Rows.lean`; `list-spread-keeps-identity` only refuses more; and `lemma-any-checker` was in code Verus
didn't read when that was run, and now fails `GivenLemmas`'s proof. `no-hash-check` passed too until `run_proof` promised what the first line names. The reader's
plants are the reader's, and aren't among these.

**The rows written by hand.** Each function promises that if it gives a conclusion, the rule of the same name in
`lean.rs` gives the same term, and `lean.rs` says what the Lean of that name says:

| Row | Lean | Rust | proved |
|---|---|---|---|
| `resolution` | `resolution` | `apply::resolution`, with `literals`, `clause_of`, `pivot_sides`, `without` | yes |
| `chain_m_resolution` | `chainMResolution` | `apply::chain_m_resolution` | yes |
| `reordering` | `reordering` | `apply::reordering` | yes |
| `and_elim` | `andElim` | `apply::and_elim`, with `nth_item` | yes |
| `and_intro` | `andIntro` | `apply::and_intro` | yes |
| `cnf_and_neg` | `cnfAndNeg` | `apply::cnf_and_neg`, with `each_negated` | yes |
| `symm` | `symm` | `apply::symm` | yes |
| `trans` | `trans` | `apply::trans` | yes |
| `cong` | `cong`, `congUnderQuantifier` | `apply::cong`, with `with_last_replaced` | yes |
| `nary_cong` | `naryCong` | `apply::nary_cong` | yes |
| `process_scope` | `processScope` | `apply::process_scope` | yes |
| `distinct-elim` | `distinctElim` | `apply::distinct_elim` | yes |
| `distinct_values` | `distinctValues` | `apply::distinct_values`, `arith::are_distinct_values` | yes |
| `aci_norm` | `aciNorm` | `apply::aci_norm`, with `flattened` | yes |
| `instantiate` | `instantiate` | `apply::instantiate`, with `Terms::substitute` | yes |
| `skolemize` | `skolemize` | `apply::skolemize`, with `Terms::substitute` | yes |
| `skolem_intro` | `skolemIntro` | `apply::skolem_intro` | yes |
| `alpha_equiv` | `alphaEquiv` | `apply::alpha_equiv`, with `renamed` | yes |
| `exists-elim` | `existsElim` | `apply::exists_elim` | yes |
| `quant-var-elim-eq` | `quantVarElimEq` | `apply::quant_var_elim_eq`, with `Terms::substitute` | yes |
| `quant-miniscope-and` | `quantMiniscopeAnd` | `apply::quant_miniscope_and` | yes |
| `quant-miniscope-or` | `quantMiniscopeOr` | `apply::quant_miniscope_or`, with `binders_of` | yes |
| `quant-unused-vars` | `quantUnusedVars` | `apply::quant_unused_vars` | yes |
| `quant-merge-prenex` | `quantMergePrenex` | `apply::quant_merge_prenex`, with `merged_prenex` | yes |
| `dt_split` | `dtSplit` | `apply::dt_split` | yes |
| `dt-inst` | `dtInst` | `apply::dt_inst` | yes |
| `dt-collapse-selector` | `dtCollapseSelector` | `apply::dt_collapse_selector` | yes |
| `dt-collapse-tester` | `dtCollapseTester` | `apply::dt_collapse_tester` | yes |
| `dt-cons-eq` | `dtConsEq` | `apply::dt_cons_eq` | yes |
| `dt-cons-eq-clash` | `dtConsEqClash` | `apply::dt_cons_eq_clash` | yes |
| `lemma` | `.lemma` in `checkCommand` | `apply::lemma` | yes |
| `evaluate` | `evaluate` | `arith::evaluate` | yes |
| `arith_sum_ub` | `arithSumUb` | `arith::arith_sum_ub` | yes |
| `arith_mult_pos`, `arith_mult_neg` | `arithMultPos`, `arithMultNeg` | `arith::arith_multiply` | yes |
| `arith_poly_norm` | `arithPolyNorm` | `arith::arith_poly_norm` | yes, as below |
| `arith_poly_norm_rel` | `arithPolyNormRel` | `arith::arith_poly_norm_rel` | yes |
| `arith_trichotomy` | `arithTrichotomy` | `arith::arith_trichotomy`, with `relation_denied` | yes |
| `int_tight_ub`, `int_tight_lb` | `intTightUb`, `intTightLb` | `arith::int_tighten` | yes |
| `int_geq_scaled` | `intGeqScaled` | `arith::int_geq_scaled` | yes |
| `int_eq_scaled` | `intEqScaled` | `arith::int_eq_scaled` | yes |
| the eight rows whose variable spreads into a list, `cnf_and_pos` and `cnf_or_neg` among them | `Checker/Rules/Lists.lean` | `schema::apply_row` | yes, as below |

`arith_poly_norm` is one rule in two programs over different data: Lean's normal form is a list that folds a product
from the right, and the Rust's is a sorted map that folds it from the left. So what `lean.rs` mirrors of it is Lean's
program, line for line, and `coefficients.rs` proves that program is one function of its monomials: every operation
says what it does to a monomial's coefficient, a product can be gathered either way (`lemma_mul_assoc`), and two forms
with one coefficient everywhere have the difference `isZero` asks of (`lemma_difference_is_zero`). `says` in `arith.rs`
ties a map to Lean's list: each key has the coefficient the list gives its atoms, and each monomial the list gives a
coefficient is some key. The promise is one way, so the Rust may refuse what Lean's takes, and it does: `-` that isn't
binary and `-` of more than one, which Lean reads as an atom, and any polynomial past `POLYNOMIAL_TERMS` or `i128`.

**The rows that are data.** `schema::apply_row` is what `apply_schema` does once it has read a row's four texts, and
it promises that what it gives is what `row_apply` in `lean.rs`, which is Lean's `Row.apply`, gives on the row that
text says. `shape_of`, `vars_of_row` and `kind_named` in `lean.rs` read a row's text as `lean_term` and `KINDS` do in
`translate/rows_from_table.py`, which writes `Rows.lean`, so both start from one table: `match_shape`, `match_shapes`,
`build_shape`, `kind_fits` and `kinds_fit` are Lean's `matchShape`, `matchShapes`, `buildShape`, `Kind.fits` and
`Row.kindsFit`. That covers all 105 rows at once, whatever their text says. A row is 113 here with the eight that hold
a `List`: Lean writes those eight out in `Lists.lean`, and `build_shape` here says what they do, so that they agree
with `boolOrDeMorgan` and the rest is compared by reading each row's text. To say it, `apply_row` asks what Lean
asks. A kind is held to its word when a variable is bound: `Array` a map, `Index` a sort that keys a map, which `Terms::keys_a_map`
finds in the arena. And every variable a row names must be bound, and named once. No row of the table meets any of
these as a new refusal. A row's numeral is `0` or `1`, which is all the table holds.

What a row's text reads as is the reader's proof, and a run holds each step to it by `row_says` in `ledger.rs`.

**A step, `Judge` in `judge.rs`.** Past the table above: `Judge::premises` is `State.premisesOf`, `Judge::by_computed` is
`stepConclusion` for a row written by hand and `.lemma` for `lemma`, `Judge::by_row` is `Row.apply` for a row of data,
and each keeps only what is Bool-sorted, as `checkedConclusion` does.

## What's assumed

- **Lean's kernel and those three axioms**, which C-12 names in the trusted base.
- **`Meaning.lean` says what the SMT-LIB text means.** No proof can show that, so a person has to read it.
  It is short. A plant that changes a meaning breaks only the lemma restating it or a `Witnesses` theorem,
  because a changed meaning changes what the claim is. Its choices:
  - A term that isn't well sorted gets a meaningless value, and the checker refuses every formula that
    isn't Bool-sorted, so an accepted formula never reaches one.
  - A sort's elements are any non-empty set, in Lean's `Type`.
  - A map sort's values are any set of functions from its keys closed under `store`, chosen by the model,
    and a function is held to one value at a key of the wrong sort, so `=` on maps is extensional.
  - A datatype's values are its constructors over values of their fields' sorts, built finitely.
  - A witness holds its place in one list of values making its `forall` false, chosen by Lean's choice, and
    otherwise some value of its sort. Two witnesses whose formulas hold at the same values are one value,
    which SMT-LIB doesn't say. That can't reach a claim: the checker refuses a question holding a witness,
    and any model of a witness-free claim gives a model here with the same truth.
- **The reader read the question right.** `translate/proof_to_lean.py` writes a question's text as Lean
  terms, and `accepted` in `Replay/<Question>.lean` is about what it wrote. A wrong reading of a proof can
  only be refused, but a wrong reading of a question would be accepted about another question.
  `InPlainWords` and `Link.Billing` don't rest on it: each proof there is judged against a statement or a
  question in Lean. The rest do. The reader follows `text.rs`, and agreeing on the proofs above is its
  evidence.
- **The Rust reader reads a question as cvc5 and Z3 do.** A proof is judged against what it reads, and a stored
  proof asks no solver, so a text a solver read otherwise would be an answer the store changed. To SMT-LIB
  `|true|` is `true`. A reader that took the bar for a letter accepted proofs of questions with a model
  (`a_binder_quoted_true`, and with no reserved word, `a_binder_quoted_as_the_constant`) and of a fact inside
  what a solver reads as one name (`a_fact_inside_a_quoted_name`). A solver also keeps names of its own whatever a
  question declares: cvc5 reads `abs` under a constructor of that name as the theory's, and Z3 reads `is-c` as its
  tester of `c`. A constructor is injective and a selector reads its field, so a proof over one holds of neither, and
  both checkers accepted proofs of what each solver finds a model of (`a_constructor_named_as_a_solvers_function`,
  `a_selector_named_as_a_solvers_tester`). So a question holds only printable ASCII, a line's end and a tab; only
  numerals and simple symbols, so no bar; no word SMT-LIB reserves and no sort's name a solver keeps; no constructor
  or selector named as a solver's own function (`is_solvers_function` in `text.rs`, asked of cvc5 1.4.2 and Z3 4.15.4
  over the names their programs hold, so a new version wants asking again); no name said twice; no `(x)`; and no call
  of what a binder hides. That is shown and not proven, by the same cases and corpus, and nothing says the list is
  whole. A reading it misses would be a proof accepted about another question. The difference we know of and take is
  in what's refused. cvc5 refuses `(declare-fun abs (Int) Int)`,
  as a theory's name, and `(+ 1)`. Z3 and the reader read both, the first as any function at all. A proof over a
  function a question declares holds of any function, the theory's too, so neither reaches a false claim. That goes
  for `declare-fun` and `declare-const` alone.
- **The question is the right question.** `../link/` proves it for the translation's small model of the
  IR, which is the translation's proof to widen. Nothing yet builds an app's questions in Rust.

## Where the two differ

C-12 wants Verus to prove the Rust applies exactly these rules, and the checks to fail if they disagree.
These are the differences known. `both.py` and the cases find a difference where they reach, and only
Verus can say there are no others.

- **Lean has no limits.** The Rust refuses a number past `i128`, an overflow in arithmetic, a term past
  128 levels or 1,048,576 nodes and a polynomial past 4,096 monomials. Lean's checker refuses none of
  these, though the reader stops at the two term limits, as a kernel can't walk those terms. So past a
  limit a proof could pass Lean and fail the Rust.
- **What only the reader does.** A proof's hash, `RepeatedName`, a name that isn't declared, a selector or a
  name said twice, a reserved word declared, a constructor or selector named as a solver's own function, a word or
  character a solver could read otherwise, and the two term limits are the reader's work: Lean's checker has numbers and terms, and no text. A question's hash isn't
  modelled. The reader's refusals follow `text.rs` and `declare_datatype` as read, so `both/signatures.txt`
  compares them with the Rust's.
- **A checker's identity.** Lean doesn't model it. `proof-gate judge-as-another-checker` holds the Rust to it:
  a lemma counts for nothing once it is another checker's.

## What's not done

- **Verus's mirror of Lean is compared by reading.** `lean.rs` says what Lean says only as far as a reader who holds
  the two side by side can tell. Nothing proves they agree, and two things hold them together. `checks/core-proofs/mirror.py`
  pins each pair's text in `mirror.txt`, so neither side moves without someone saying they read the two again, and it
  fails on a definition of the Lean a rule's code answers to with no pair and no reason. That forces the reading and
  doesn't do it. And the cases in `both/` run the Rust, which Verus holds to `lean.rs`, against Lean's own checker on
  488 edges, which is what catches a mirror that says something else where a case reaches it.
- **Where `lean.rs` says more than Lean on what no run reaches.** `build_shape` reads a row's `(and)` as `true`, where Lean
  has `.app .and []`, and a row of `Singleton` or `List` has no `Row` in Lean: no row of the table writes either but as
  `Lists.lean` does, and that is read off the table, not proved. `is_key` answers for a sort outside the table where Lean
  has no such sort, and `sig_fits` is why a run has none. An independent read of the two, rule by rule, found no other.
- **The checks run these only where they have Lean.** `checks/49-lean-checker` runs `check.sh`, and a machine with
  no Lean can't pass it. So `checks/43-small-checker` also holds the Rust checker to every case here, with no
  Lean, though only `check.sh` holds the two to each other.
- **The two tables are one only where the data is.** `Rows.lean` comes from the Rust table's schema rows,
  and `check.sh` fails if they are stale. The by-hand rows in Lean follow what `lean.rs` says, as read.
- **Lemmas between questions.** Lean checks a cited lemma's proof again under the citing question's
  declarations, taking both questions' together. A lemma proved under other declarations isn't modelled,
  and neither is `Acceptance` or the checker's identity.
- **That each lemma in `known` was refuted.** Lean's `hknown` asks it, and no Verus proof says it: `GivenLemmas::accepted`
  counts a lemma only when its `Acceptance` names the hash of its question as read, under this checker, and nothing proved
  says what an `Acceptance` is of. Three things would close it.
  1. *An `Acceptance` holds what it names.* Its fields are private and `accept_by` alone makes one, and Verus reads it:
     what it makes holds the text of a question `run_proof` accepted (`earned_by`). A type invariant on `Acceptance` would
     carry that to each lemma a later run is given, but `#[verifier::type_invariant]` is a `verifier::` attribute, which
     `open_marks.py` refuses as a trust escape, so a lemma given to `GivenLemmas` is still taken as `check_by` made it.
  2. *One hash, one question.* From "this lemma's question hashes to what its `Acceptance` names" to "this is the question
     that was accepted" takes SHA-256 having no collision among the texts a run sees. No proof can say that of a hash, so
     it would be a new row in `docs/TRUSTED-BASE.md`, which is Sesh's to add. This takes the way with no new trust: an
     `Acceptance` keeps its question's canonical text, and `accepted` compares that text as well as the hash, for one
     comparison of a question's text per lemma cited. The hash then finds the lemma and proves nothing.
  3. *`hash.rs` read by Verus*, which only the first way of (2) needs whole. `Hash` is a type Verus reads, and `sha256`
     isn't: it calls `rotate_right`, `to_be_bytes`, `from_be_bytes` and `as_chunks`, of which the pinned vstd states
     nothing. It would be written in what vstd does state, shifts, `wrapping_add` and indexing, and proved against a
     statement of FIPS 180-4 that a person reads, as `Meaning.lean` is read. The second way needs none of it.
  With (1) and the second way of (2), each lemma in `known` is one `lean::accepts` took, which
  `accepted_proof_refutes_the_facts` says is refuted, under its own question's declarations: the bullet above says what
  is not modelled of a lemma cited under others.
- **The mutation corpus `checks/43-small-checker` runs doesn't go through Lean.** Only the corpus above does, and
  the few broken proofs in `Replay/Refused.lean`.
- **`arith_trichotomy` takes its two literals in one order.** cvc5 writes them in either, and both are sound, but
  that check's mutants hold that a proof with a step's premises swapped is broken, and a rule that takes both orders
  accepts that mutant. So the row asks for `=`, `<`, `>` in that order, and a proof written the other way is refused.
- **The questions are the manifest's, written by the kinds SPEC names**, since no app's questions exist yet. An
  app's question may need a rule the table lacks too, and then its proof is refused, never accepted wrongly.
  Nothing here handles `Real`, division, strings or bit-vectors, and neither does the Rust checker.
  cvc5 reasons about integers through real numbers now and then: `arith-int-geq-tighten` and `arith-int-eq-conflict`.
  The translator writes those steps in integers, `int_geq_scaled` and `int_eq_scaled`, where it can read back each step
  it takes the place of, so an edited one is refused. Those rows are proved like any other, and the translator is
  trusted for nothing. It writes `distinct-card-conflict` over Booleans out in rows the table has.

## Running it

Lean 4.34.0, pinned in `lean-toolchain`. `LEAN_BIN` is the directory holding `lean` and `lake`, if they
aren't on `PATH`.

```sh
LEAN_BIN=... ./check.sh             # builds everything, runs both checkers, writes axioms.out (a minute)
LEAN_BIN=... plants/run.py          # runs the plants, writes plants.out (several minutes)
plants/rust.py --workers 4          # plants bugs in the Rust, on a copy of HEAD, writes plants_rust.out
plants/rust.py --gate --workers 4   # the same, each held to checks/43-small-checker, writes plants_gate.out
python3 -I translate/both.py <proof-gate>   # writes Replay/ and both.out, with the Rust checker's verdicts
python3 -I translate/rows_from_table.py <table.rs>   # writes Rows.lean, RuleTable.lean and Axioms.lean
proof-gate translate <question> --cvc5 <path>   # a question's proof, for stored/
```

`check.sh` runs Lean in the same memory-limited scope the checks use, since `temper-v2` has no
command for it. `translate/proof_to_lean.py` is untrusted, as every translator is.

## Where things are

| | |
|---|---|
| `Checker/Syntax.lean` | terms, sorts, what a question declares and which signatures have a model |
| `Checker/Meaning.lean` | what a term means, and `Holds` |
| `Checker/Sorts.lean` | the sort check, proved right |
| `Checker/Substitution.lean` | substitution, and what a term's value depends on |
| `Checker/Models.lean` | a signature Lean's checker takes has a model |
| `Checker/Rules/Schema.lean` | rows as data: applying one, and why a valid row is a sound rule |
| `Checker/Rules/Rows.lean` | the rows that are data, each with its theorem, generated |
| `Checker/Rules/` | the rows written by hand, each beside its soundness theorem |
| `Checker/RuleTable.lean` | the table: every row, and `every_rule_is_sound`, generated |
| `Checker/Proof.lean` | commands, the checker, and what accepting a proof means |
| `Checker/Witnesses.lean` | false rows that aren't sound, and which signatures have models |
| `translate/` | reading the proof language into Lean, and running both checkers |
| `stored/` | cvc5's proofs of the manifest's questions, in the proof language |
| `both/` | the cases each row's edges, whole proofs and signatures go through both on |
| `Replay/` | what went through both, generated, plus `InPlainWords` and `Refused` |
| `plants/run.py` | the planted bugs in Lean's rules and meanings |
| `plants/rust.py` | the planted bugs in the Rust checker, each of which the comparison must see |
| `crates/temper-check/src/checker/lean.rs` | Lean's checker as Verus specifications, which the Rust is proved to do |
| `../link/` | from an accepted proof to the translation's `Question.Valid`, and on to a rule |
