import Checker.Rules.Common

/-!
# Constants: `evaluate`, `distinct_values` and `distinct-elim`

`evaluate` works out a term that holds only literals, as `evaluate_term` in `arith.rs` does: every
argument is worked out first, but for `ite`, which takes only the branch its condition names. A literal
means the same in every model.
-/

namespace Checker

/-- What `evaluate` can reach. -/
inductive Literal where
  | bool (b : Bool)
  | int (n : Int)
  deriving DecidableEq

def Literal.toTerm : Literal → Term
  | .bool b => .bool b
  | .int n => .int n

def Literal.asBool? : Literal → Option Bool
  | .bool b => some b
  | .int _ => none

def Literal.asInt? : Literal → Option Int
  | .int n => some n
  | .bool _ => none

/-- An operator on literals. Any other shape can't be worked out. -/
def literalsApplied : Head → List Literal → Option Literal
  | .not, [.bool a] => some (.bool (!a))
  | .and, ls => (ls.mapM Literal.asBool?).map fun bs => .bool (bs.all id)
  | .or, ls => (ls.mapM Literal.asBool?).map fun bs => .bool (bs.any id)
  | .implies, [.bool a, .bool b] => some (.bool (!a || b))
  | .xor, [.bool a, .bool b] => some (.bool (a != b))
  | .eq, [a, b] => some (.bool (decide (a = b)))
  | .add, ls => (ls.mapM Literal.asInt?).map fun ns => .int (ns.foldr (· + ·) 0)
  | .mul, ls => (ls.mapM Literal.asInt?).map fun ns => .int (ns.foldr (· * ·) 1)
  | .neg, [.int a] => some (.int (-a))
  | .sub, [.int a, .int b] => some (.int (a - b))
  | .lt, [.int a, .int b] => some (.bool (decide (a < b)))
  | .le, [.int a, .int b] => some (.bool (decide (a ≤ b)))
  | .gt, [.int a, .int b] => some (.bool (decide (a > b)))
  | .ge, [.int a, .int b] => some (.bool (decide (a ≥ b)))
  | _, _ => none

mutual
  /-- The literal a term works out to, if it holds only literals. -/
  def workedOut : Term → Option Literal
    | .bool b => some (.bool b)
    | .int n => some (.int n)
    | .app .ite args => workedOutIte args
    | .app h args => (workedOutList args).bind (literalsApplied h)
    | _ => none

  def workedOutList : List Term → Option (List Literal)
    | [] => some []
    | t :: ts =>
        match workedOut t, workedOutList ts with
        | some l, some ls => some (l :: ls)
        | _, _ => none

  /-- `ite` takes only the branch its condition names. -/
  def workedOutIte : List Term → Option Literal
    | [] => none
    | c :: rest =>
        match workedOut c with
        | some (.bool pick) => workedOutBranch pick rest
        | _ => none

  def workedOutBranch (pick : Bool) : List Term → Option Literal
    | [] => none
    | a :: rest =>
        match rest with
        | [] => none
        | b :: more =>
            match more with
            | [] => if pick then workedOut a else workedOut b
            | _ :: _ => none
end

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

/-- A literal's value. -/
def Literal.value (m : Model sig) : Literal → Value m.carrier
  | .bool b => .ofBool b
  | .int n => .ofInt n

@[simp] theorem Literal.eval_toTerm (l : Literal) : eval m l.toTerm env = l.value m := by
  cases l <;> simp [Literal.toTerm, Literal.value]

theorem Literal.value_inj {a b : Literal} : a.value m = b.value m ↔ a = b := by
  cases a <;> cases b <;> simp [Literal.value]

theorem map_asBool {ls : List Literal} {bs : List Bool} (h : ls.mapM Literal.asBool? = some bs) :
    (ls.map (Literal.value m)).map (·.asBool) = bs := by
  induction ls generalizing bs with
  | nil => simpa using h
  | cons l ls ih =>
      simp only [List.mapM_cons, Option.pure_def, Option.bind_eq_bind, Option.bind_eq_some_iff,
        Option.some.injEq] at h
      obtain ⟨b, hb, rest, hr, rfl⟩ := h
      cases l with
      | bool x =>
          simp only [Literal.asBool?, Option.some.injEq] at hb; subst hb
          simp [Literal.value, ih hr]
      | int _ => simp [Literal.asBool?] at hb

theorem map_asInt {ls : List Literal} {ns : List Int} (h : ls.mapM Literal.asInt? = some ns) :
    (ls.map (Literal.value m)).map (·.asInt) = ns := by
  induction ls generalizing ns with
  | nil => simpa using h
  | cons l ls ih =>
      simp only [List.mapM_cons, Option.pure_def, Option.bind_eq_bind, Option.bind_eq_some_iff,
        Option.some.injEq] at h
      obtain ⟨n, hn, rest, hr, rfl⟩ := h
      cases l with
      | int x =>
          simp only [Literal.asInt?, Option.some.injEq] at hn; subst hn
          simp [Literal.value, ih hr]
      | bool _ => simp [Literal.asInt?] at hn

theorem sumOf_eq (vs : List (Value m.carrier)) :
    Head.sumOf m vs = (vs.map (·.asInt)).foldr (· + ·) 0 := by
  induction vs <;> simp_all [Head.sumOf]

theorem productOf_eq (vs : List (Value m.carrier)) :
    Head.productOf m vs = (vs.map (·.asInt)).foldr (· * ·) 1 := by
  induction vs <;> simp_all [Head.productOf]

/-- An operator on literals gives what the head means on their values. -/
theorem literalsApplied_value {h : Head} {ls : List Literal} {r : Literal}
    (hr : literalsApplied h ls = some r) :
    r.value m = Head.meaning m h (ls.map (Literal.value m)) := by
  unfold literalsApplied at hr
  split at hr <;> first | (simp at hr; done) | skip
  case h_2 ls =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨bs, hb, rfl⟩ := hr
    have hbs := map_asBool (m := m) hb
    subst hbs
    simp [Head.meaning, Literal.value, List.all_map, Function.comp_def]
  case h_3 ls =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨bs, hb, rfl⟩ := hr
    have hbs := map_asBool (m := m) hb
    subst hbs
    simp [Head.meaning, Literal.value, List.any_map, Function.comp_def]
  case h_7 ls =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨ns, hn, rfl⟩ := hr
    simp [Head.meaning, Literal.value, sumOf_eq, map_asInt hn]
  case h_8 ls =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨ns, hn, rfl⟩ := hr
    simp [Head.meaning, Literal.value, productOf_eq, map_asInt hn]
  case h_6 a b =>
    simp only [Option.some.injEq] at hr; subst hr
    cases a <;> cases b <;> simp [Head.meaning, Literal.value]
  all_goals
    simp only [Option.some.injEq] at hr; subst hr
    simp [Head.meaning, Literal.value]
    try exact decide_eq_decide.2 Iff.rfl

mutual
  /-- A term that works out to a literal has that literal's value. -/
  theorem workedOut_value : ∀ {t : Term} {l : Literal}, workedOut t = some l →
      eval m t env = l.value m
    | .bool _, l, h | .int _, l, h => by
        simp only [workedOut, Option.some.injEq] at h; subst h
        simp [Literal.value]
    | .app f args, l, h => by
        cases f
        case ite =>
          simp only [workedOut] at h
          simp only [eval, evalList_eq_map]
          exact workedOutIte_value h
        all_goals
          simp only [workedOut, Option.bind_eq_some_iff] at h
          obtain ⟨ls, hls, hl⟩ := h
          rw [literalsApplied_value hl]
          simp only [eval, workedOutList_value hls]
    | .var _, _, h | .quant _ _ _, _, h | .witness _ _, _, h => by simp [workedOut] at h

  theorem workedOutList_value : ∀ {ts : List Term} {ls : List Literal},
      workedOutList ts = some ls → evalList m ts env = ls.map (Literal.value m)
    | [], ls, h => by simp only [workedOutList, Option.some.injEq] at h; subst h; simp [evalList]
    | t :: ts, ls, h => by
        simp only [workedOutList] at h
        split at h
        · rename_i l rest h1 h2
          simp only [Option.some.injEq] at h; subst h
          simp [evalList, workedOut_value h1, workedOutList_value h2]
        · simp at h

  theorem workedOutIte_value : ∀ {ts : List Term} {l : Literal}, workedOutIte ts = some l →
      Head.meaning m .ite (ts.map (eval m · env)) = l.value m
    | [], l, h => by simp [workedOutIte] at h
    | c :: rest, l, h => by
        simp only [workedOutIte] at h
        split at h
        · rename_i pick hc
          exact workedOutBranch_value (workedOut_value hc) h
        · simp at h

  theorem workedOutBranch_value {pick : Bool} {c : Term} (hc : eval m c env = .ofBool pick) :
      ∀ {ts : List Term} {l : Literal}, workedOutBranch pick ts = some l →
        Head.meaning m .ite ((c :: ts).map (eval m · env)) = l.value m
    | [], l, h => by simp [workedOutBranch] at h
    | a :: rest, l, h => by
        cases rest with
        | nil => simp [workedOutBranch] at h
        | cons b more =>
            cases more with
            | nil =>
                simp only [workedOutBranch] at h
                split at h
                · rename_i hp; subst hp
                  simp [Head.meaning, hc, workedOut_value h]
                · rename_i hp
                  simp only [Bool.not_eq_true] at hp; subst hp
                  simp [Head.meaning, hc, workedOut_value h]
            | cons _ _ => simp [workedOutBranch] at h
end

end Lemmas

/-- `t = v`, where `v` is the literal `t` works out to. -/
def evaluate : RuleFn
  | _, _, [t] => (workedOut t).map fun l => .eq t l.toTerm
  | _, _, _ => none

theorem evaluate_is_sound : Sound evaluate := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold evaluate at h
  split at h
  · rename_i t
    simp only [Option.map_eq_some_iff] at h
    obtain ⟨l, hl, rfl⟩ := h
    simp [workedOut_value hl]
  · simp at h

/-! ## Values that differ -/

mutual
  /-- Whether two terms are values that differ: literals that are not one, or constructor terms whose
  heads, or some pair of arguments, differ. -/
  def areDistinct : Term → Term → Bool
    | .int a, .int b => a != b
    | .bool a, .bool b => a != b
    | .app h as, .app g bs =>
        match h, g with
        | .ctor _ c, .ctor _ c' => c != c' || areDistinctList as bs
        | _, _ => false
    | _, _ => false

  def areDistinctList : List Term → List Term → Bool
    | a :: as, b :: bs => areDistinct a b || areDistinctList as bs
    | _, _ => false
end

section Distinct

variable {sig : Signature} {m : Model sig} {env : Env m}

mutual
  theorem values_differ : ∀ {a b : Term}, areDistinct a b = true → eval m a env ≠ eval m b env
    | .int x, .int y, h => by
        simp only [areDistinct, bne_iff_ne] at h
        simpa using h
    | .bool x, .bool y, h => by
        simp only [areDistinct, bne_iff_ne] at h
        simpa using h
    | .app h as, .app g bs, hd => by
        simp only [areDistinct] at hd
        split at hd
        · rename_i d c d' c'
          simp only [eval, Head.meaning, ne_eq, Value.data.injEq, not_and]
          simp only [Bool.or_eq_true, bne_iff_ne] at hd
          rcases hd with hd | hd
          · exact fun he => (hd he).elim
          · exact fun _ => list_values_differ hd
        · simp at hd
    | .var _, _, h | .quant _ _ _, _, h | .witness _ _, _, h | .int _, .var _, h | .int _, .bool _, h
    | .int _, .app _ _, h | .int _, .quant _ _ _, h | .int _, .witness _ _, h | .bool _, .var _, h
    | .bool _, .int _, h | .bool _, .app _ _, h | .bool _, .quant _ _ _, h
    | .bool _, .witness _ _, h | .app _ _, .var _, h | .app _ _, .bool _, h
    | .app _ _, .int _, h | .app _ _, .quant _ _ _, h | .app _ _, .witness _ _, h => by
        simp [areDistinct] at h

  theorem list_values_differ : ∀ {as bs : List Term}, areDistinctList as bs = true →
      evalList m as env ≠ evalList m bs env
    | a :: as, b :: bs, h => by
        simp only [areDistinctList, Bool.or_eq_true] at h
        simp only [evalList, ne_eq, List.cons.injEq, not_and]
        rcases h with h | h
        · exact fun he => (values_differ h he).elim
        · exact fun _ => list_values_differ h
    | [], _, h | _ :: _, [], h => by simp [areDistinctList] at h
end

end Distinct

/-- `a ≠ b` for two different values -/
def distinctValues : RuleFn
  | _, _, [a, b] => if areDistinct a b then some (.not (.eq a b)) else none
  | _, _, _ => none

theorem distinctValues_is_sound : Sound distinctValues := by
  open_rule distinctValues
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i a b hd
    simp only [holds_not, holds_eq]
    exact values_differ hd
  · simp at h

/-! ## `distinct` -/

/-- `xᵢ ≠ xⱼ` for each pair of a list, each in order. -/
def differingPairs : List Term → List Term
  | [] => []
  | x :: xs => xs.map (fun y => .not (.eq x y)) ++ differingPairs xs

theorem allDifferent_iff {sig : Signature} {m : Model sig} {env : Env m} : ∀ xs : List Term,
    Head.allDifferent m (xs.map (eval m · env)) = true ↔ ∀ e ∈ differingPairs xs, Holds m env e
  | [] => by simp [Head.allDifferent, differingPairs]
  | x :: xs => by
      have ih := allDifferent_iff (m := m) (env := env) xs
      simp only [List.map_cons, Head.allDifferent, Bool.and_eq_true, List.all_map, List.all_eq_true,
        decide_eq_true_eq, differingPairs, List.mem_append, List.mem_map, or_imp, forall_and,
        forall_exists_index, and_imp, forall_apply_eq_imp_iff₂, holds_not, holds_eq,
        Function.comp_def, ih]

theorem alwaysBool_differingPairs : ∀ {xs : List Term} {e : Term}, e ∈ differingPairs xs →
    alwaysBool e = true
  | [], e, h => by simp [differingPairs] at h
  | x :: xs, e, h => by
      simp only [differingPairs, List.mem_append, List.mem_map] at h
      rcases h with ⟨_, _, rfl⟩ | h
      · rfl
      · exact alwaysBool_differingPairs h

/-- `distinct x₀ … xₙ` is each pair differing -/
def distinctElim : RuleFn
  | _, _, [.eq (.app .distinct xs) d] =>
      if andOf (differingPairs xs) = d then some (.eq (.app .distinct xs) d) else none
  | _, _, _ => none

theorem distinctElim_is_sound : Sound distinctElim := by
  open_rule distinctElim
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i xs d hd
    subst hd
    apply holds_eq_of_iff rfl (alwaysBool_andOf_of fun _ he => alwaysBool_differingPairs he)
    rw [holds_andOf, ← allDifferent_iff]
    simp [Holds]
  · simp at h

end Checker
