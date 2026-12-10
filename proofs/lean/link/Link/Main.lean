import Link.Print

/-!
# An accepted proof means the question is valid, and so the rule holds

`accepted_proof_means_the_question_is_valid` is the step neither proof had alone: an assignment of the
question's variables is a model of what `printQuestion` wrote, in which the printed question has the
question's value. So if the checker accepts a refutation of the question's negation, no assignment makes
the question false. `accepted_proofs_mean_the_rule_holds` puts that with the translation's own theorem.
-/

namespace Link

open Translation (ValueType Field LogicSlot Assignment Question)
open Classical

/-- Each sort's elements, in the model an assignment gives. -/
abbrev Elements : Checker.Name → Type := fun _ => String ⊕ Nat

/-- A value of a value type, as a value of its sort. -/
def valueOf : (t : ValueType) → t.Value → Checker.Value Elements
  | .bool, value => .bool value
  | .int, value => .int value
  | .text, value => .elem "Text" (.inl value)
  | .status, value => .elem "Status" (.inl value)
  | .recordId, value => .elem "RecordId" (.inr value)

theorem valueOf_inj {t : ValueType} {a b : t.Value} : valueOf t a = valueOf t b ↔ a = b := by
  cases t <;> simp [valueOf]

/-- What a leaf holds, under an assignment. -/
def Leaf.value (values : Assignment) : Leaf → Checker.Value Elements
  | .var slot field => valueOf field.type (values slot field)
  | .text value => .elem "Text" (.inl value)
  | .status value => .elem "Status" (.inl value)
  | .recordId value => .elem "RecordId" (.inr value)

theorem lookup_signature (ls : List Leaf) (f : String) :
    (ls.map fun l => (l.name, ([] : List Checker.Ty), l.sort)).lookup f =
      (firstNamed f ls).map fun l => ([], l.sort) := by
  induction ls with
  | nil => rfl
  | cons l ls ih =>
      simp only [List.map_cons, List.lookup, firstNamed]
      by_cases h : l.name = f
      · simp [h]
      · have : (f == l.name) = false := by simp [Ne.symm h]
        simp [this, h, ih]

theorem firstNamed_name {f : String} {l : Leaf} : ∀ {ls : List Leaf}, firstNamed f ls = some l →
    l.name = f
  | [], h => by simp [firstNamed] at h
  | k :: ks, h => by
      simp only [firstNamed] at h
      split at h
      · simp only [Option.some.injEq] at h; subst h; assumption
      · exact firstNamed_name h

/-- The sort of what a leaf holds. -/
theorem Leaf.value_sorted (ls : List Leaf) (values : Assignment) (l : Leaf)
    {A : Checker.Arrays Elements} :
    Checker.HasSort (signatureOf ls) A (l.value values) l.sort := by
  have hv (t : ValueType) (v : t.Value) :
      Checker.HasSort (signatureOf ls) A (valueOf t v) (sortOfType t) := by
    cases t
    · exact .bool _
    · exact .int _
    · exact .elem _ _ (by simp [signatureOf])
    · exact .elem _ _ (by simp [signatureOf])
    · exact .elem _ _ (by simp [signatureOf])
  cases l with
  | var slot field => exact hv _ _
  | text _ => exact .elem _ _ (by simp [signatureOf])
  | status _ => exact .elem _ _ (by simp [signatureOf])
  | recordId _ => exact .elem _ _ (by simp [signatureOf])

/-- The model an assignment gives. -/
noncomputable def modelOf (ls : List Leaf) (values : Assignment) : Checker.Model (signatureOf ls) :=
  Checker.noDataModel (signatureOf ls) rfl Elements (fun _ => .inr 0)
    (fun f _ =>
      match firstNamed f ls with
      | some l => l.value values
      | none => .bool false)
    (by
      intro f tys r args h _
      simp only [Checker.Signature.symbolOf, signatureOf, lookup_signature,
        Option.map_eq_some_iff] at h
      obtain ⟨l, hl, he⟩ := h
      simp only [Prod.mk.injEq] at he
      simp only [hl]
      rw [← he.2]
      exact Leaf.value_sorted ls values l)

section

variable {ls : List Leaf} {values : Assignment} {env : Checker.Env (modelOf ls values)}

theorem eval_leaf (hgood : namesAreGood ls = true) {l : Leaf} (hl : l ∈ ls) :
    Checker.eval (modelOf ls values) (.app (.symbol l.name) []) env = l.value values := by
  simp only [namesAreGood, List.all_eq_true, beq_iff_eq] at hgood
  rw [Checker.eval_symbol]
  show (match firstNamed l.name ls with
    | some l => l.value values
    | none => .bool false) = l.value values
  rw [hgood l hl]

theorem eval_literal (hgood : namesAreGood ls = true) (t : ValueType) (v : t.Value)
    (hl : ∀ l ∈ literalLeaves t v, l ∈ ls) :
    Checker.eval (modelOf ls values) (literalTerm t v) env = valueOf t v := by
  cases t
  · simp only [literalTerm, Checker.eval_bool]; rfl
  · simp only [literalTerm, Checker.eval_int]; rfl
  · exact eval_leaf (l := .text v) hgood (hl (.text v) (by simp [literalLeaves]))
  · exact eval_leaf (l := .status v) hgood (hl (.status v) (by simp [literalLeaves]))
  · exact eval_leaf (l := .recordId v) hgood (hl (.recordId v) (by simp [literalLeaves]))

/-- **A printed term has the term's value**, in the model an assignment gives. -/
theorem eval_print (hgood : namesAreGood ls = true) :
    ∀ {t : ValueType} (q : Translation.Term t), (∀ l ∈ leaves q, l ∈ ls) →
      Checker.eval (modelOf ls values) (print q) env = valueOf t (q.eval values)
  | _, .var slot field, hl =>
      eval_leaf (l := .var slot field) hgood (hl (.var slot field) (by simp [leaves]))
  | t, .const v, hl => eval_literal hgood t v (by simpa [leaves] using hl)
  | _, .eq a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_eq, Translation.Term.eval, eval_print hgood a hl.1,
        eval_print hgood b hl.2]
      show Checker.Value.bool _ = Checker.Value.bool _
      congr 1
      exact decide_eq_decide.2 valueOf_inj
  | _, .lt a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_lt, Translation.Term.eval, eval_print hgood a hl.1,
        eval_print hgood b hl.2]
      show Checker.Value.bool _ = Checker.Value.bool _
      congr 1
  | _, .add a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_add, Translation.Term.eval, List.map_cons, List.map_nil,
        eval_print hgood a hl.1, eval_print hgood b hl.2]
      show Checker.Value.int (_ + (_ + 0)) = Checker.Value.int (_ + _)
      simp only [Int.add_zero]
      rfl
  | _, .sub a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_sub, Translation.Term.eval, eval_print hgood a hl.1,
        eval_print hgood b hl.2]
      rfl
  | _, .neg a, hl => by
      simp only [leaves] at hl
      simp only [print, Checker.eval_not, Translation.Term.eval, eval_print hgood a hl]
      rfl
  | _, .conj a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_and, Translation.Term.eval, List.map_cons, List.map_nil,
        eval_print hgood a hl.1, eval_print hgood b hl.2]
      generalize Translation.Term.eval values a = x
      generalize Translation.Term.eval values b = y
      cases x <;> cases y <;> rfl
  | _, .disj a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_or, Translation.Term.eval, List.map_cons, List.map_nil,
        eval_print hgood a hl.1, eval_print hgood b hl.2]
      generalize Translation.Term.eval values a = x
      generalize Translation.Term.eval values b = y
      cases x <;> cases y <;> rfl
  | _, .implies a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_implies, Translation.Term.eval, eval_print hgood a hl.1,
        eval_print hgood b hl.2]
      rfl
  | _, .ite c a b, hl => by
      simp only [leaves, List.mem_append, or_imp, forall_and] at hl
      simp only [print, Checker.eval_ite, Translation.Term.eval, eval_print hgood c hl.1.1,
        eval_print hgood a hl.1.2, eval_print hgood b hl.2]
      generalize Translation.Term.eval values c = x
      cases x <;> rfl

end

/-- Two distinct literal leaves of the same sort evaluate to distinct values in `modelOf`. -/
theorem distinctPair_holds {ls : List Leaf} {values : Assignment} {env : Checker.Env (modelOf ls values)}
    (hgood : namesAreGood ls = true) {a b : Leaf} (ha : a ∈ ls) (hb : b ∈ ls)
    {f : Checker.Term} (hf : distinctPair a b = some f) :
    Checker.Holds (modelOf ls values) env f := by
  unfold distinctPair at hf
  split at hf
  · rename_i hcond
    simp only [Bool.and_eq_true, bne_iff_ne, ne_eq] at hcond
    obtain ⟨hkind, hne⟩ := hcond
    simp only [Option.some.injEq] at hf
    subst hf
    simp only [Checker.Holds, Checker.eval_not, Checker.eval_eq,
      eval_leaf hgood ha, eval_leaf hgood hb]
    have hval : a.value values ≠ b.value values := by
      cases a <;> cases b <;> simp [sameLiteralKind] at hkind
      · intro heq; simp [Leaf.value] at heq; exact hne (congrArg Leaf.text heq)
      · intro heq; simp [Leaf.value] at heq; exact hne (congrArg Leaf.status heq)
      · intro heq; simp [Leaf.value] at heq; exact hne (congrArg Leaf.recordId heq)
    show (!decide (a.value values = b.value values)) = true
    simp [hval]
  · simp at hf

theorem mem_dedupLeaves {k : Leaf} : ∀ {ls : List Leaf}, k ∈ dedupLeaves ls → k ∈ ls
  | [], h => by simp [dedupLeaves] at h
  | l :: rest, h => by
      simp only [dedupLeaves] at h
      split at h
      · exact List.mem_cons_of_mem l (mem_dedupLeaves h)
      · rcases List.mem_cons.1 h with rfl | htail
        · exact List.mem_cons_self
        · exact List.mem_cons_of_mem l (mem_dedupLeaves htail)

theorem distinctPairsFrom_hold {ls : List Leaf} {values : Assignment} {env : Checker.Env (modelOf ls values)}
    (hgood : namesAreGood ls = true) :
    ∀ {ks : List Leaf}, (∀ k ∈ ks, k ∈ ls) →
      ∀ f ∈ distinctPairsFrom ks, Checker.Holds (modelOf ls values) env f
  | [], _, _, hf => by simp [distinctPairsFrom] at hf
  | a :: rest, hsub, f, hf => by
      simp only [distinctPairsFrom, List.mem_append, List.mem_filterMap] at hf
      rcases hf with ⟨b, hb, hpair⟩ | htail
      · exact distinctPair_holds hgood (hsub a (by simp)) (hsub b (by simp [hb])) hpair
      · exact distinctPairsFrom_hold hgood (fun k hk => hsub k (by simp [hk])) f htail

theorem distinctLiterals_hold {ls : List Leaf} {values : Assignment} {env : Checker.Env (modelOf ls values)}
    (hgood : namesAreGood ls = true) :
    ∀ f ∈ distinctLiterals ls, Checker.Holds (modelOf ls values) env f :=
  distinctPairsFrom_hold hgood (fun _ hk => mem_dedupLeaves hk)

/-- **A proof using distinctness of distinct literals means the question is valid.** -/
theorem accepted_proof_with_distinct_means_valid {q : Question} {sig : Checker.Signature}
    {fact : Checker.Term} {commands : List Checker.Command}
    (hprinted : printQuestion q = some (sig, fact))
    (haccepted : Checker.accepts sig [] (distinctLiterals (leaves q) ++ [.not fact]) commands = true) :
    q.Valid := by
  intro values
  simp only [printQuestion] at hprinted
  split at hprinted
  · rename_i hgood
    simp only [Option.some.injEq, Prod.mk.injEq] at hprinted
    obtain ⟨rfl, rfl⟩ := hprinted
    have hclaim := Checker.accepted_proof_means_the_claim_holds (known := [])
      (givens := distinctLiterals (leaves q)) (by simp)
      (by simpa using haccepted) (modelOf (leaves q) values) (modelOf (leaves q) values).someEnv
      (modelOf (leaves q) values).someEnv_sorted (distinctLiterals_hold hgood)
    rw [Checker.Holds, eval_print hgood q (fun _ h => h)] at hclaim
    exact hclaim
  · simp at hprinted

/-- **Accepted proofs (with distinctness of distinct literals) mean the rule holds on every run.** -/
theorem accepted_proofs_with_distinct_mean_the_rule_holds {app : Translation.App}
    {rule : Translation.Rule} {questions : List Question}
    (htranslated : Translation.questionsFor app rule = some questions)
    (hproved : ∀ q ∈ questions, ∃ sig fact commands, printQuestion q = some (sig, fact) ∧
      Checker.accepts sig [] (distinctLiterals (leaves q) ++ [.not fact]) commands = true) :
    rule.HoldsOnEveryRun app :=
  Translation.valid_questions_mean_the_rule_holds app rule questions htranslated fun q hq => by
    obtain ⟨_, _, _, hprinted, haccepted⟩ := hproved q hq
    exact accepted_proof_with_distinct_means_valid hprinted haccepted

/-- **A proof the checker accepts means the question is valid.** The checker's refutation of a question's
negation, over what `printQuestion` declares, means no assignment makes the question false. The checker's
meaning and the translation's meet here. -/
theorem accepted_proof_means_the_question_is_valid {q : Question} {sig : Checker.Signature}
    {fact : Checker.Term} {commands : List Checker.Command}
    (hprinted : printQuestion q = some (sig, fact))
    (haccepted : Checker.accepts sig [] [.not fact] commands = true) : q.Valid := by
  intro values
  simp only [printQuestion] at hprinted
  split at hprinted
  · rename_i hgood
    simp only [Option.some.injEq, Prod.mk.injEq] at hprinted
    obtain ⟨rfl, rfl⟩ := hprinted
    have hclaim := Checker.accepted_proof_means_the_claim_holds (known := []) (givens := []) (by simp)
      (by simpa using haccepted) (modelOf (leaves q) values) (modelOf (leaves q) values).someEnv
      (modelOf (leaves q) values).someEnv_sorted (by simp)
    rw [Checker.Holds, eval_print hgood q (fun _ h => h)] at hclaim
    exact hclaim
  · simp at hprinted

/-- **Accepted proofs mean the rule holds.** If the translation asks questions of an app's rule, and the
checker accepts a proof of each, the rule holds on every run, for any number of records. A solver or an
agent writes the proofs, and nothing else about them is trusted. -/
theorem accepted_proofs_mean_the_rule_holds {app : Translation.App} {rule : Translation.Rule}
    {questions : List Question} (htranslated : Translation.questionsFor app rule = some questions)
    (hproved : ∀ q ∈ questions, ∃ sig fact commands, printQuestion q = some (sig, fact) ∧
      Checker.accepts sig [] [.not fact] commands = true) :
    rule.HoldsOnEveryRun app :=
  Translation.valid_questions_mean_the_rule_holds app rule questions htranslated fun q hq => by
    obtain ⟨_, _, _, hprinted, haccepted⟩ := hproved q hq
    exact accepted_proof_means_the_question_is_valid hprinted haccepted

end Link
