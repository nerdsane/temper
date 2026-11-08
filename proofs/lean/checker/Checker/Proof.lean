import Checker.RuleTable

/-!
# A proof, and what accepting one means

A proof is a list of lines, as the Rust checker's language has `assume`, `suppose`, `step` and
`discharge`. Each line proves a formula from the assumptions it rests on, which the checker works out
and carries with it, so `assume` and `suppose` are one line here. Accepting a line never takes the
proof's word for anything: its conclusion is computed from the rule table, and only a Bool-sorted one
is kept.

The theorem to read is `accepted_proof_means_the_claim_holds`.
-/

namespace Checker

/-- One line of a proof. A premise is the position of an earlier line. -/
inductive Line where
  /-- `f`, resting on the assumption `f`. -/
  | assume (f : Term)
  /-- A rule of the table applied to earlier lines. -/
  | apply (rule : Rule) (premises : List Nat) (args : List Term)
  /-- `f → c` from a line proving `c`, which no longer rests on `f`. -/
  | scope (f : Term) (premise : Nat)
  /-- `(Q x. a) = (Q x. b)` from a line proving `a = b`. What that line rests on must not mention
  `x`, or the equation would only hold for the `x` the assumptions talk about. -/
  | congUnderBinder (q : Binder) (x : Var) (premise : Nat)
  /-- `¬ (f₁ ∧ … ∧ fₙ)` for a list of facts a proof has already refuted, which the checker knows. -/
  | lemma (facts : List Term)
  deriving Repr

/-- What a line has proved: `concl`, given `hyps`. -/
structure Proved where
  hyps : List Term
  concl : Term
  deriving Repr

/-- The rule's premises, and all they rest on. -/
def premisesOf (done : List Proved) : List Nat → Option (List Proved)
  | [] => some []
  | i :: rest =>
      match done[i]?, premisesOf done rest with
      | some p, some ps => some (p :: ps)
      | _, _ => none

/-- What a line proves, given the refutations already accepted and the lines before it, or `none` if
it is not accepted. -/
def checkLine (sig : Signature) (known : List (List Term)) (done : List Proved) :
    Line → Option Proved
  | .assume f =>
      if sortOf sig f = some .bool then some ⟨[f], f⟩ else none
  | .apply rule premises args =>
      match premisesOf done premises with
      | none => none
      | some ps =>
          match rule.conclude sig (ps.map (·.concl)) args with
          | none => none
          | some c =>
              if sortOf sig c = some .bool then some ⟨ps.flatMap (·.hyps), c⟩ else none
  | .scope f premise =>
      match done[premise]? with
      | none => none
      | some p =>
          let c := Term.implies f p.concl
          if sortOf sig c = some .bool then some ⟨p.hyps.filter (· ≠ f), c⟩ else none
  | .congUnderBinder q x premise =>
      match done[premise]? with
      | some ⟨hyps, .eq a b⟩ =>
          let c := Term.eq (.bind q x a) (.bind q x b)
          if hyps.all (fun h => !Term.hasFree x h) ∧ sortOf sig c = some .bool then
            some ⟨hyps, c⟩
          else none
      | _ => none
  | .lemma facts =>
      let c := Term.not (andOf facts)
      if known.contains facts ∧ sortOf sig c = some .bool then some ⟨[], c⟩ else none

/-- Check every line in order, each seeing those before it. -/
def checkLines (sig : Signature) (known : List (List Term)) (done : List Proved) :
    List Line → Option (List Proved)
  | [] => some done
  | l :: ls =>
      match checkLine sig known done l with
      | none => none
      | some p => checkLines sig known (done ++ [p]) ls

/-- The first line the checker refuses, for whoever is reading a refusal. -/
def firstRefusedLine (sig : Signature) (known : List (List Term)) (done : List Proved) (i : Nat) :
    List Line → Option Nat
  | [] => none
  | l :: ls =>
      match checkLine sig known done l with
      | none => some i
      | some p => firstRefusedLine sig known (done ++ [p]) (i + 1) ls

/-- A line's claim is true: in every model, for any values of the free variables, whenever what
it rests on holds, its conclusion holds. -/
def Proved.Valid (sig : Signature) (p : Proved) : Prop :=
  ∀ (m : Model sig) (env : Env m), env.Sorted →
    (∀ h ∈ p.hyps, Holds m env h) → Holds m env p.concl

/-- A list of facts can't all hold, in any model. -/
def Refuted (sig : Signature) (facts : List Term) : Prop :=
  ∀ (m : Model sig) (env : Env m), env.Sorted → ¬ ∀ f ∈ facts, Holds m env f

/-- What the checker keeps of every line: its claim is true, and it is Bool-sorted. -/
def Proved.Good (sig : Signature) (p : Proved) : Prop :=
  p.Valid sig ∧ sortOf sig p.concl = some .bool

theorem premisesOf_spec {sig : Signature} {done : List Proved}
    (hdone : ∀ p ∈ done, p.Good sig) :
    ∀ {is : List Nat} {ps : List Proved}, premisesOf done is = some ps → ∀ p ∈ ps, p.Good sig
  | [], ps, h => by
      simp only [premisesOf, Option.some.injEq] at h; subst h; simp
  | i :: rest, ps, h => by
      simp only [premisesOf] at h
      split at h
      · rename_i p ps' h1 h2
        simp only [Option.some.injEq] at h; subst h
        intro q hq
        simp only [List.mem_cons] at hq
        rcases hq with rfl | hq
        · exact hdone _ (List.mem_of_getElem? h1)
        · exact premisesOf_spec hdone h2 q hq
      · simp at h

/-- Every line the checker accepts makes a true claim. This is where the table's soundness
theorems and the assumption tracking come together. -/
theorem checkLine_good {sig : Signature} {known : List (List Term)} {done : List Proved} {l : Line}
    {p : Proved} (hknown : ∀ facts ∈ known, Refuted sig facts)
    (hdone : ∀ q ∈ done, q.Good sig) (h : checkLine sig known done l = some p) : p.Good sig := by
  cases l with
  | assume f =>
      simp only [checkLine] at h
      split at h
      · rename_i hs
        simp only [Option.some.injEq] at h; subst h
        refine ⟨fun m env _ hh => hh f (by simp), hs⟩
      · simp at h
  | apply rule premises args =>
      simp only [checkLine] at h
      split at h
      · simp at h
      · rename_i ps hps
        split at h
        · simp at h
        · rename_i c hc
          split at h
          · rename_i hs
            simp only [Option.some.injEq] at h; subst h
            refine ⟨fun m env hEnv hh => ?_, hs⟩
            have hgood := premisesOf_spec hdone hps
            refine every_rule_is_sound rule sig _ args c hc ?_ hs m env hEnv ?_
            · intro q hq
              obtain ⟨q', hq', rfl⟩ := List.mem_map.1 hq
              exact (hgood q' hq').2
            · intro q hq
              obtain ⟨q', hq', rfl⟩ := List.mem_map.1 hq
              refine (hgood q' hq').1 m env hEnv fun g hg => hh g ?_
              simp only [List.mem_flatMap]
              exact ⟨q', hq', hg⟩
          · simp at h
  | scope f premise =>
      simp only [checkLine] at h
      split at h
      · simp at h
      · rename_i q hq
        split at h
        · rename_i hs
          simp only [Option.some.injEq] at h; subst h
          refine ⟨fun m env hEnv hh => ?_, hs⟩
          simp only [holds_implies]
          intro hf
          refine (hdone q (List.mem_of_getElem? hq)).1 m env hEnv fun g hg => ?_
          by_cases hgf : g = f
          · subst hgf; exact hf
          · exact hh g (by simp [hg, hgf])
        · simp at h
  | congUnderBinder b x premise =>
      simp only [checkLine] at h
      split at h
      · rename_i hyps a c hq
        split at h
        · rename_i hcond
          simp only [Option.some.injEq] at h; subst h
          obtain ⟨hfree, hs⟩ := hcond
          refine ⟨fun m env hEnv hh => ?_, hs⟩
          have hvalid := (hdone _ (List.mem_of_getElem? hq)).1
          simp only [holds_eq, eval_bind]
          apply binderMeaning_congr
          intro v hv
          have hh' : ∀ g ∈ hyps, Holds m (env.set x v) g := fun g hg => by
            have hnf : Term.hasFree x g = false := by
              simpa using (List.all_eq_true.1 hfree) g hg
            simp only [Holds]
            rw [eval_set_not_free x v g env hnf]
            exact hh g hg
          simpa only [holds_eq] using hvalid m _ (hEnv.set hv) hh'
        · simp at h
      · simp at h
  | lemma facts =>
      simp only [checkLine] at h
      split at h
      · rename_i hcond
        simp only [Option.some.injEq] at h; subst h
        obtain ⟨hk, hs⟩ := hcond
        refine ⟨fun m env hEnv _ => ?_, hs⟩
        rw [holds_not, holds_andOf]
        exact hknown facts (by simpa using hk) m env hEnv
      · simp at h

/-- Checking more lines keeps every line good. -/
theorem checkLines_good {sig : Signature} {known : List (List Term)}
    (hknown : ∀ facts ∈ known, Refuted sig facts) :
    ∀ {lines : List Line} {done result : List Proved}, (∀ q ∈ done, q.Good sig) →
      checkLines sig known done lines = some result → ∀ q ∈ result, q.Good sig
  | [], done, result, hdone, h => by
      simp only [checkLines, Option.some.injEq] at h; subst h; exact hdone
  | l :: ls, done, result, hdone, h => by
      simp only [checkLines] at h
      split at h
      · simp at h
      · rename_i p hp
        refine checkLines_good hknown (lines := ls) ?_ h
        intro q hq
        simp only [List.mem_append, List.mem_singleton] at hq
        rcases hq with hq | rfl
        · exact hdone q hq
        · exact checkLine_good hknown hdone hp

/-- A proof is accepted when every line checks, its last line concludes the claim, and that line
rests only on the given assumptions: a proof cut short, one that proves something else and one
that added an assumption are all refused. -/
def accepts (sig : Signature) (known : List (List Term)) (assumptions : List Term) (claim : Term)
    (lines : List Line) : Bool :=
  match checkLines sig known [] lines with
  | none => false
  | some done =>
      match done.getLast? with
      | none => false
      | some last => last.concl == claim && last.hyps.all (assumptions.contains ·)

/-- **A proof the rules accept means the claim holds**: in every model and for any values of the
free variables, if the assumptions hold, the claim holds. -/
theorem accepted_proof_means_the_claim_holds {sig : Signature} {known : List (List Term)}
    {assumptions : List Term} {claim : Term} {lines : List Line}
    (hknown : ∀ facts ∈ known, Refuted sig facts)
    (h : accepts sig known assumptions claim lines = true)
    (m : Model sig) (env : Env m) (hEnv : env.Sorted)
    (hassumed : ∀ a ∈ assumptions, Holds m env a) : Holds m env claim := by
  simp only [accepts] at h
  split at h
  · simp at h
  · rename_i done hdone
    split at h
    · simp at h
    · rename_i last hlast
      simp only [Bool.and_eq_true, beq_iff_eq, List.all_eq_true, List.contains_iff_mem] at h
      obtain ⟨rfl, hrests⟩ := h
      have hall := checkLines_good hknown (fun q hq => absurd hq (by simp)) hdone
      refine (hall last (List.mem_of_getLast? hlast)).1 m env hEnv fun g hg => ?_
      exact hassumed g (hrests g hg)

/-- A refutation the rules accept is one more refutation a later proof can cite as a lemma. -/
theorem accepted_refutation_is_refuted {sig : Signature} {known : List (List Term)}
    {facts : List Term} {lines : List Line} (hknown : ∀ f ∈ known, Refuted sig f)
    (h : accepts sig known facts .false_ lines = true) : Refuted sig facts := by
  intro m env hEnv hfacts
  have := accepted_proof_means_the_claim_holds hknown h m env hEnv hfacts
  simp at this

/-- **A refutation the rules accept means the claim holds**: a proof of `false` from the givens and
the claim's negation, which is what a solver writes, means the givens imply the claim. -/
theorem accepted_refutation_means_the_claim_holds {sig : Signature} {known : List (List Term)}
    {givens : List Term} {claim : Term} {lines : List Line}
    (hknown : ∀ f ∈ known, Refuted sig f)
    (h : accepts sig known (givens ++ [.not claim]) .false_ lines = true)
    (m : Model sig) (env : Env m) (hEnv : env.Sorted)
    (hgiven : ∀ g ∈ givens, Holds m env g) : Holds m env claim := by
  apply Classical.byContradiction
  intro hnot
  refine accepted_refutation_is_refuted hknown h m env hEnv fun a ha => ?_
  simp only [List.mem_append, List.mem_singleton] at ha
  rcases ha with ha | rfl
  · exact hgiven a ha
  · simpa using hnot

/-- **The rules cannot prove `false` from nothing** over a signature that has a model. So the
theorems above are not empty: the checker accepts no proof of everything. -/
theorem no_accepted_proof_of_false {sig : Signature} (m : Model sig) {known : List (List Term)}
    (hknown : ∀ f ∈ known, Refuted sig f) (lines : List Line) :
    accepts sig known [] .false_ lines = false := by
  apply Classical.byContradiction
  intro hne
  have hacc : accepts sig known [] .false_ lines = true := by simpa using hne
  have := accepted_proof_means_the_claim_holds hknown hacc m m.someEnv m.someEnv_sorted (by simp)
  simp at this

end Checker
