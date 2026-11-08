import Checker.RuleTable
import Checker.Models

/-!
# A proof, and what accepting one means

A proof is a list of commands, as the Rust checker's language has them (`crates/temper-check/src/
checker/mod.rs`): `let`, `assume`, `suppose`, `step` and `discharge`. `checkCommand` does what `Run`
does there. A scope's steps can't be named once it closes, a step's conclusion is computed and only a
Bool-sorted one is kept, and a proof counts when it ends on `false` outside any scope. It names the
question it proves by giving its facts, and only those can be assumed.

Names are numbers here: each command gets the next one, and a premise is the number of a visible step.

The theorem to read is `accepted_proof_means_the_claim_holds`.
-/

namespace Checker

/-- One command of a proof. -/
inductive Command where
  /-- `let`: a term must exist for a proof to name it. What it names is written out here. -/
  | read (t : Term)
  /-- `f`, which must be one of the question's facts. -/
  | assume (f : Term)
  /-- Opens a scope: `f` holds until it closes. -/
  | suppose (f : Term)
  /-- A rule of the table applied to visible steps. If it states a conclusion, that must be the one
  the rule gives. -/
  | step (rule : Rule) (premises : List Nat) (args : List Term) (stated : Option Term)
  /-- `¬ (f₁ ∧ … ∧ fₙ)` for facts another accepted proof refuted. -/
  | lemma (premises : List Nat) (which : Nat) (stated : Option Term)
  /-- Closes the innermost scope: `f → c`, from a visible step proving `c`. -/
  | discharge (premise : Nat)
  deriving Repr

/-- A scope: what it supposes, and the steps visible only until it closes, each with its number. -/
structure Frame where
  assumption : Term
  lines : List (Nat × Term)
  deriving Repr

/-- Where a proof has got to. -/
structure State where
  /-- The steps outside any scope. -/
  top : List (Nat × Term) := []
  /-- The open scopes, the innermost first. -/
  frames : List Frame := []
  /-- The last conclusion reached outside any scope. -/
  lastAtTop : Option Term := none
  /-- The next command's number. -/
  next : Nat := 0
  deriving Repr

namespace State

/-- What a visible step concluded. -/
def visible (s : State) (i : Nat) : Option Term :=
  (s.frames.findSome? fun f => f.lines.lookup i).or (s.top.lookup i)

/-- What the open scopes suppose. -/
def opens (s : State) : List Term := s.frames.map (·.assumption)

/-- Records a command's conclusion in the innermost scope open. -/
def conclude (s : State) (c : Term) : State :=
  match s.frames with
  | [] => { s with top := (s.next, c) :: s.top, lastAtTop := some c, next := s.next + 1 }
  | f :: rest =>
      { s with frames := { f with lines := (s.next, c) :: f.lines } :: rest, next := s.next + 1 }

/-- What each of these steps concluded, if all are visible. -/
def premisesOf (s : State) : List Nat → Option (List Term)
  | [] => some []
  | i :: rest =>
      match s.visible i, premisesOf s rest with
      | some p, some ps => some (p :: ps)
      | _, _ => none

end State

/-- Whether a term, or each term of a list, exists. An argument that doesn't refuses the step. -/
def argumentExists (sig : Signature) : Term → Bool
  | .app .list ts => ts.all fun t => (sortOf sig t).isSome
  | t => (sortOf sig t).isSome

/-- `(Q xs. a) = (Q xs. b)` from a step proving `a = b`, or `(Q xs. a) = (Q xs. a)` from none. Such an
equation must hold at every value of the variables, and one resting on an assumption about a variable
holds only at the values that assumption allows, so no open scope may suppose anything of them. -/
def congUnderQuantifier (opens : List Term) (q : Quantifier) (vs : List Var) (body : Term) :
    List Term → Option Term
  | [] =>
      if vs.all (fun v => opens.all (!Term.hasFree v ·)) then
        some (.eq (.quant q vs body) (.quant q vs body))
      else none
  | [.eq a b] =>
      if a = body ∧ vs.all (fun v => opens.all (!Term.hasFree v ·)) then
        some (.eq (.quant q vs body) (.quant q vs b))
      else none
  | _ => none

/-- What a step concludes. -/
def stepConclusion (sig : Signature) (opens : List Term) (rule : Rule) (ps args : List Term) :
    Option Term :=
  match rule, args with
  | .cong, [.quant q vs body] => congUnderQuantifier opens q vs body ps
  | _, _ => rule.conclude sig ps args

/-- A step with its conclusion checked: Bool-sorted, and what it states if it states one. -/
def checkedConclusion (sig : Signature) (stated : Option Term) (c : Term) : Option Term :=
  if sortOf sig c = some .bool ∧ (stated = none ∨ stated = some c) then some c else none

/-- What a command makes of a state, given the question's facts and the refutations already accepted,
or `none` if it is refused. -/
def checkCommand (sig : Signature) (known : List (List Term)) (facts : List Term) (s : State) :
    Command → Option State
  | .read t => if (sortOf sig t).isSome then some { s with next := s.next + 1 } else none
  | .assume f => if facts.contains f then some (s.conclude f) else none
  | .suppose f =>
      if sortOf sig f = some .bool then
        some { s with frames := ⟨f, [(s.next, f)]⟩ :: s.frames, next := s.next + 1 }
      else none
  | .step rule premises args stated =>
      match s.premisesOf premises with
      | none => none
      | some ps =>
          if args.all (argumentExists sig) then
            match stepConclusion sig s.opens rule ps args with
            | none => none
            | some c => (checkedConclusion sig stated c).map s.conclude
          else none
  | .lemma premises which stated =>
      match s.premisesOf premises, known[which]? with
      | some _, some refuted =>
          (checkedConclusion sig stated (.not (andOf refuted))).map s.conclude
      | _, _ => none
  | .discharge premise =>
      match s.visible premise, s.frames with
      | some c, f :: rest =>
          let implication := Term.implies f.assumption c
          if sortOf sig implication = some .bool then
            some (State.conclude { s with frames := rest } implication)
          else none
      | _, _ => none

/-- Runs every command in order. -/
def runCommands (sig : Signature) (known : List (List Term)) (facts : List Term) (s : State) :
    List Command → Option State
  | [] => some s
  | c :: cs =>
      match checkCommand sig known facts s c with
      | none => none
      | some s' => runCommands sig known facts s' cs

/-- The first command refused, counted from zero, for whoever is reading a refusal. -/
def firstRefused (sig : Signature) (known : List (List Term)) (facts : List Term) (s : State) :
    List Command → Option Nat
  | [] => none
  | c :: cs =>
      match checkCommand sig known facts s c with
      | none => some s.next
      | some s' => firstRefused sig known facts s' cs

/-- A question the checker will read: a signature with a model, and facts that are Bool-sorted, closed
and hold no solver's name, as the Rust question reader has them. -/
def isQuestion (sig : Signature) (facts : List Term) : Bool :=
  sig.wellFormed && facts.all fun f => sortOf sig f == some .bool && f.isPlainFact

/-- **A proof the checker accepts**: every command checks, it ends on `false`, and no scope is open. -/
def accepts (sig : Signature) (known : List (List Term)) (facts : List Term)
    (commands : List Command) : Bool :=
  isQuestion sig facts &&
    match runCommands sig known facts {} commands with
    | none => false
    | some s => s.frames.isEmpty && s.lastAtTop == some .false_

/-- These facts can't all hold, in any model. -/
def Refuted (sig : Signature) (facts : List Term) : Prop :=
  ∀ (m : Model sig) (env : Env m), env.Sorted → ¬ ∀ f ∈ facts, Holds m env f

/-! ## Why accepting means what it should -/

/-- A step's claim: it is Bool-sorted, and true wherever what it rests on is. -/
def Follows (sig : Signature) (hyps : List Term) (c : Term) : Prop :=
  sortOf sig c = some .bool ∧
    ∀ (m : Model sig) (env : Env m), env.Sorted → (∀ h ∈ hyps, Holds m env h) → Holds m env c

theorem Follows.weaken {sig : Signature} {hyps hyps' : List Term} {c : Term}
    (h : Follows sig hyps c) (hsub : ∀ a ∈ hyps, a ∈ hyps') : Follows sig hyps' c :=
  ⟨h.1, fun m env hEnv hh => h.2 m env hEnv fun a ha => hh a (hsub a ha)⟩

/-- The steps of each open scope rest on the question's facts and that scope and those around it. -/
def FramesGood (sig : Signature) (facts : List Term) : List Frame → Prop
  | [] => True
  | f :: rest =>
      sortOf sig f.assumption = some .bool ∧ FramesGood sig facts rest ∧
        ∀ l ∈ f.lines, Follows sig (facts ++ (f :: rest).map (·.assumption)) l.2

/-- What a checked state knows. -/
structure State.Good (sig : Signature) (facts : List Term) (s : State) : Prop where
  top : ∀ l ∈ s.top, Follows sig facts l.2
  frames : FramesGood sig facts s.frames
  last : ∀ c, s.lastAtTop = some c → Follows sig facts c

section Good

variable {sig : Signature} {facts : List Term}

/-- A step visible in a scope follows from the facts and every scope open. -/
theorem frames_visible : ∀ {frames : List Frame} {i : Nat} {c : Term}, FramesGood sig facts frames →
    frames.findSome? (fun f => f.lines.lookup i) = some c →
    Follows sig (facts ++ frames.map (·.assumption)) c
  | [], _, _, _, h => by simp at h
  | f :: rest, i, c, hg, h => by
      simp only [List.findSome?_cons] at h
      split at h
      · rename_i b hb
        simp only [Option.some.injEq] at h; subst h
        exact hg.2.2 _ (mem_of_lookup hb)
      · refine (frames_visible hg.2.1 h).weaken ?_
        intro a ha
        simp only [List.mem_append, List.map_cons, List.mem_cons] at ha ⊢
        rcases ha with ha | ha
        · exact .inl ha
        · exact .inr (.inr ha)

theorem State.Good.visible {s : State} (hs : s.Good sig facts) {i : Nat} {c : Term}
    (h : s.visible i = some c) : Follows sig (facts ++ s.opens) c := by
  simp only [State.visible, Option.or_eq_some_iff] at h
  rcases h with h | ⟨_, h⟩
  · exact frames_visible hs.frames h
  · exact (hs.top _ (mem_of_lookup h)).weaken fun a ha => List.mem_append_left _ ha

theorem State.Good.premises {s : State} (hs : s.Good sig facts) :
    ∀ {is : List Nat} {ps : List Term}, s.premisesOf is = some ps →
      ∀ p ∈ ps, Follows sig (facts ++ s.opens) p
  | [], ps, h => by simp only [State.premisesOf, Option.some.injEq] at h; subst h; simp
  | i :: rest, ps, h => by
      simp only [State.premisesOf] at h
      split at h
      · rename_i p ps' h1 h2
        simp only [Option.some.injEq] at h; subst h
        intro q hq
        simp only [List.mem_cons] at hq
        rcases hq with rfl | hq
        · exact hs.visible h1
        · exact hs.premises h2 q hq
      · simp at h

/-- Recording a conclusion that follows from the facts and every open scope keeps a state good. -/
theorem State.Good.conclude {s : State} (hs : s.Good sig facts) {c : Term}
    (hc : Follows sig (facts ++ s.opens) c) : (s.conclude c).Good sig facts := by
  simp only [State.conclude]
  split
  · rename_i hf
    have hc' : Follows sig facts c := hc.weaken fun a ha => by
      simpa [State.opens, hf] using ha
    refine ⟨?_, by simpa [hf] using hs.frames, ?_⟩
    · intro l hl
      simp only [List.mem_cons] at hl
      rcases hl with rfl | hl
      · exact hc'
      · exact hs.top l hl
    · intro c' hc''
      simp only [Option.some.injEq] at hc''
      exact hc'' ▸ hc'
  · rename_i f rest hf
    have hframes := hs.frames
    rw [hf] at hframes
    refine ⟨hs.top, ⟨hframes.1, hframes.2.1, ?_⟩, hs.last⟩
    intro l hl
    simp only [List.mem_cons] at hl
    rcases hl with rfl | hl
    · simpa [State.opens, hf] using hc
    · simpa using hframes.2.2 l hl

/-- What congruence under a quantifier gives, and what it checked. -/
theorem congUnderQuantifier_spec {opens : List Term} {q : Quantifier} {vs : List Var} {body c : Term}
    {ps : List Term} (h : congUnderQuantifier opens q vs body ps = some c) :
    vs.all (fun v => opens.all (!Term.hasFree v ·)) = true ∧
      ((c = .eq (.quant q vs body) (.quant q vs body)) ∨
        ∃ b, ps = [.eq body b] ∧ c = .eq (.quant q vs body) (.quant q vs b)) := by
  unfold congUnderQuantifier at h
  split at h
  · split at h
    · simp only [Option.some.injEq] at h
      exact ⟨by assumption, .inl h.symm⟩
    · simp at h
  · split at h
    · rename_i a b hcond
      simp only [Option.some.injEq] at h
      rw [hcond.1]
      exact ⟨hcond.2, .inr ⟨b, rfl, h.symm⟩⟩
    · simp at h
  · simp at h

/-- Congruence under a quantifier is sound when neither the facts nor the open scopes mention its
variables. -/
theorem congUnderQuantifier_follows {hyps : List Term} {q : Quantifier} {vs : List Var} {body c : Term}
    {ps : List Term} (hclosed : ∀ v ∈ vs, ∀ h ∈ hyps, Term.hasFree v h = false)
    (hps : ∀ p ∈ ps, Follows sig hyps p) (hc : sortOf sig c = some .bool)
    (hshape : (c = .eq (.quant q vs body) (.quant q vs body)) ∨
      ∃ b, ps = [.eq body b] ∧ c = .eq (.quant q vs body) (.quant q vs b)) :
    Follows sig hyps c := by
  refine ⟨hc, fun m env hEnv hh => ?_⟩
  rcases hshape with rfl | ⟨b, rfl, rfl⟩
  · simp
  · rw [holds_eq]
    simp only [eval]
    apply quantMeaning_congr
    intro as has
    have hEnv' := hEnv.setAll has
    have hprem := (hps (.eq body b) (by simp)).2 m _ hEnv' fun g hg => by
      simp only [Holds]
      rw [eval_setAll_not_free as g env fun v hv => hclosed v hv g hg]
      exact hh g hg
    simpa only [holds_eq] using hprem

/-- A step either is congruence under a quantifier or does what its row says. -/
theorem stepConclusion_cases {sig : Signature} {opens : List Term} {rule : Rule} {ps args : List Term}
    {c : Term} (h : stepConclusion sig opens rule ps args = some c) :
    (∃ q vs body, congUnderQuantifier opens q vs body ps = some c) ∨
      rule.conclude sig ps args = some c := by
  unfold stepConclusion at h
  split at h
  · exact .inl ⟨_, _, _, h⟩
  · exact .inr h

/-- Every command the checker accepts keeps what it knows true. -/
theorem checkCommand_good {known : List (List Term)} (hfacts : ∀ f ∈ facts, sortOf sig f = some .bool)
    (hclosed : ∀ f ∈ facts, (Term.freeVars f).isEmpty = true)
    (hknown : ∀ r ∈ known, Refuted sig r) {s s' : State} (hs : s.Good sig facts) {c : Command}
    (h : checkCommand sig known facts s c = some s') : s'.Good sig facts := by
  cases c with
  | read t =>
      simp only [checkCommand] at h
      split at h
      · simp only [Option.some.injEq] at h; subst h
        exact ⟨hs.top, hs.frames, hs.last⟩
      · simp at h
  | assume f =>
      simp only [checkCommand] at h
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hf
        have hmem : f ∈ facts := by simpa using hf
        exact hs.conclude ⟨hfacts f hmem, fun m env _ hh => hh f (List.mem_append_left _ hmem)⟩
      · simp at h
  | suppose f =>
      simp only [checkCommand] at h
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hsort
        refine ⟨hs.top, ⟨hsort, hs.frames, ?_⟩, hs.last⟩
        intro l hl
        simp only [List.mem_singleton] at hl
        subst hl
        exact ⟨hsort, fun m env _ hh => hh f (by simp)⟩
      · simp at h
  | step rule premises args stated =>
      simp only [checkCommand] at h
      split at h
      · simp at h
      · rename_i ps hps
        split at h
        · split at h
          · simp at h
          · rename_i k hk
            simp only [Option.map_eq_some_iff] at h
            obtain ⟨k', hchecked, rfl⟩ := h
            simp only [checkedConclusion] at hchecked
            split at hchecked
            · rename_i hcond
              simp only [Option.some.injEq] at hchecked; subst hchecked
              apply hs.conclude
              have hfollow := hs.premises hps
              rcases stepConclusion_cases hk with ⟨q, vs, body, hq⟩ | hr
              · obtain ⟨hchecks, hshape⟩ := congUnderQuantifier_spec hq
                refine congUnderQuantifier_follows ?_ hfollow hcond.1 hshape
                simp only [List.all_eq_true, Bool.not_eq_true'] at hchecks
                intro v hv g hg
                simp only [List.mem_append] at hg
                rcases hg with hg | hg
                · have := hclosed g hg
                  simp only [List.isEmpty_iff] at this
                  simp [Term.hasFree, this]
                · exact hchecks v hv g hg
              · refine ⟨hcond.1, fun m env hEnv hh => ?_⟩
                exact every_rule_is_sound rule sig _ args _ hr (fun p hp => (hfollow p hp).1) hcond.1
                  m env hEnv fun p hp => (hfollow p hp).2 m env hEnv hh
            · simp at hchecked
        · simp at h
  | lemma premises which stated =>
      simp only [checkCommand] at h
      split at h
      · rename_i refuted _ hk
        simp only [Option.map_eq_some_iff] at h
        obtain ⟨k', hchecked, rfl⟩ := h
        simp only [checkedConclusion] at hchecked
        split at hchecked
        · rename_i hcond
          simp only [Option.some.injEq] at hchecked; subst hchecked
          apply hs.conclude
          refine ⟨hcond.1, fun m env hEnv _ => ?_⟩
          rw [holds_not, holds_andOf]
          exact hknown refuted (List.mem_of_getElem? hk) m env hEnv
        · simp at hchecked
      · simp at h
  | discharge premise =>
      simp only [checkCommand] at h
      split at h
      · rename_i k f rest hv hf
        split at h
        · rename_i hsort
          simp only [Option.some.injEq] at h; subst h
          have hframes := hs.frames
          rw [hf] at hframes
          have hopen := hs.visible hv
          have hrest : ({ s with frames := rest } : State).Good sig facts :=
            ⟨hs.top, hframes.2.1, hs.last⟩
          apply hrest.conclude
          refine ⟨hsort, fun m env hEnv hh => ?_⟩
          rw [holds_implies]
          intro ha
          refine hopen.2 m env hEnv fun g hg => ?_
          simp only [State.opens, hf, List.map_cons, List.mem_append, List.mem_cons] at hg
          rcases hg with hg | rfl | hg
          · exact hh g (List.mem_append_left _ hg)
          · exact ha
          · exact hh g (List.mem_append_right _ (by simpa [State.opens] using hg))
        · simp at h
      · simp at h

theorem runCommands_good {known : List (List Term)} (hfacts : ∀ f ∈ facts, sortOf sig f = some .bool)
    (hclosed : ∀ f ∈ facts, (Term.freeVars f).isEmpty = true)
    (hknown : ∀ r ∈ known, Refuted sig r) :
    ∀ {cs : List Command} {s s' : State}, s.Good sig facts →
      runCommands sig known facts s cs = some s' → s'.Good sig facts
  | [], s, s', hs, h => by
      simp only [runCommands, Option.some.injEq] at h; subst h; exact hs
  | c :: cs, s, s', hs, h => by
      simp only [runCommands] at h
      split at h
      · simp at h
      · rename_i s₁ h₁
        exact runCommands_good hfacts hclosed hknown (checkCommand_good hfacts hclosed hknown hs h₁) h

end Good

/-- **A proof the checker accepts refutes its question's facts**: they can't all hold in any model. -/
theorem accepted_proof_refutes_the_facts {sig : Signature} {known : List (List Term)}
    {facts : List Term} {commands : List Command}
    (hknown : ∀ r ∈ known, Refuted sig r) (h : accepts sig known facts commands = true) :
    Refuted sig facts := by
  simp only [accepts, Bool.and_eq_true, isQuestion, List.all_eq_true, beq_iff_eq] at h
  obtain ⟨⟨_, hq⟩, hrun⟩ := h
  split at hrun
  · simp at hrun
  · rename_i s hs
    simp only [Bool.and_eq_true, beq_iff_eq] at hrun
    have hfacts : ∀ f ∈ facts, sortOf sig f = some .bool := fun f hf => (hq f hf).1
    have hclosed : ∀ f ∈ facts, (Term.freeVars f).isEmpty = true := fun f hf => by
      have := (hq f hf).2
      simp only [Term.isPlainFact, Bool.and_eq_true] at this
      exact this.1
    have hgood := runCommands_good hfacts hclosed hknown
      (s := {}) ⟨by simp, by simp [FramesGood], by simp⟩ hs
    intro m env hEnv hall
    have := (hgood.last _ hrun.2).2 m env hEnv hall
    simp at this

/-- **A proof the checker accepts means the claim holds**: a proof of `false` from the givens and the
claim's negation, which is what the proof language has and a solver writes, means that in every model
and for any values of the free variables, if the givens hold, the claim holds. -/
theorem accepted_proof_means_the_claim_holds {sig : Signature} {known : List (List Term)}
    {givens : List Term} {claim : Term} {commands : List Command}
    (hknown : ∀ r ∈ known, Refuted sig r)
    (h : accepts sig known (givens ++ [.not claim]) commands = true)
    (m : Model sig) (env : Env m) (hEnv : env.Sorted)
    (hgiven : ∀ g ∈ givens, Holds m env g) : Holds m env claim := by
  apply Classical.byContradiction
  intro hnot
  refine accepted_proof_refutes_the_facts hknown h m env hEnv fun a ha => ?_
  simp only [List.mem_append, List.mem_singleton] at ha
  rcases ha with ha | rfl
  · exact hgiven a ha
  · simpa using hnot

/-- The signature of a question this checker accepts a proof of has a model, so a theorem about its models
is not empty. The facts have none: that is what accepting a proof of them says. -/
theorem accepted_signature_has_a_model {sig : Signature} {known : List (List Term)}
    {facts : List Term} {commands : List Command} (h : accepts sig known facts commands = true) :
    Nonempty (Model sig) := by
  simp only [accepts, isQuestion, Bool.and_eq_true] at h
  exact Signature.model_exists h.1.1

/-- **This checker's rules can't prove `false` from nothing.** So the theorems above are not empty: it
accepts no proof of everything. It says nothing of the Rust checker, which is held to this only by the
cases that go through both. -/
theorem no_accepted_proof_of_false {sig : Signature} {known : List (List Term)}
    (hknown : ∀ r ∈ known, Refuted sig r) (commands : List Command) :
    accepts sig known [] commands = false := by
  apply Classical.byContradiction
  intro hne
  have hacc : accepts sig known [] commands = true := by simpa using hne
  obtain ⟨m⟩ := accepted_signature_has_a_model hacc
  exact accepted_proof_refutes_the_facts hknown hacc m m.someEnv m.someEnv_sorted (by simp)

end Checker
