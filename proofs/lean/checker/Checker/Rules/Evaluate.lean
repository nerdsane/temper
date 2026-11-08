import Checker.Rules.Common

/-!
# Constants: `evaluate`, `distinct_values` and `distinct-elim`

`evaluate` works out an application whose arguments are literals. A literal is `.bool` or
`.int`, so what it means depends on nothing.
-/

namespace Checker

def boolsOf : List Term → Option (List Bool)
  | [] => some []
  | t :: rest =>
      match t with
      | .bool b => (boolsOf rest).map (b :: ·)
      | _ => none

def intsOf : List Term → Option (List Int)
  | [] => some []
  | t :: rest =>
      match t with
      | .int n => (intsOf rest).map (n :: ·)
      | _ => none

/-- An application to literals, worked out. -/
def applyToLiterals : Head → List Term → Option Term
  | .not, [.bool a] => some (.bool (!a))
  | .implies, [.bool a, .bool b] => some (.bool (!a || b))
  | .eq, [.bool a, .bool b] => some (.bool (decide (a = b)))
  | .eq, [.int a, .int b] => some (.bool (decide (a = b)))
  | .ite, [.bool c, a, b] => some (if c then a else b)
  | .and, ts => (boolsOf ts).map fun bs => .bool (bs.all id)
  | .or, ts => (boolsOf ts).map fun bs => .bool (bs.any id)
  | .add, ts => (intsOf ts).map fun ns => .int (ns.foldr (· + ·) 0)
  | .mul, ts => (intsOf ts).map fun ns => .int (ns.foldr (· * ·) 1)
  | .sub, [.int a, .int b] => some (.int (a - b))
  | .neg, [.int a] => some (.int (-a))
  | .lt, [.int a, .int b] => some (.bool (decide (a < b)))
  | .le, [.int a, .int b] => some (.bool (decide (a ≤ b)))
  | .gt, [.int a, .int b] => some (.bool (decide (a > b)))
  | .ge, [.int a, .int b] => some (.bool (decide (a ≥ b)))
  | _, _ => none

mutual
  /-- A term worked out to a literal, or the term itself if it can't be. -/
  def reduceConstants : Term → Term
    | .app h args =>
        let args' := reduceConstantsList args
        (applyToLiterals h args').getD (.app h args')
    | t => t

  def reduceConstantsList : List Term → List Term
    | [] => []
    | t :: ts => reduceConstants t :: reduceConstantsList ts
end

section Lemmas

variable {sig : Signature} {m : Model sig} {env : Env m}

theorem map_eval_boolsOf : ∀ {ts : List Term} {bs : List Bool}, boolsOf ts = some bs →
    ts.map (eval m · env) = bs.map Value.ofBool := by
  intro ts
  induction ts with
  | nil => intro bs h; simp only [boolsOf, Option.some.injEq] at h; subst h; rfl
  | cons t ts ih =>
      intro bs h
      simp only [boolsOf] at h
      split at h
      · simp only [Option.map_eq_some_iff] at h
        obtain ⟨rest, hr, rfl⟩ := h
        simp [ih hr]
      · simp at h

theorem map_eval_intsOf : ∀ {ts : List Term} {ns : List Int}, intsOf ts = some ns →
    ts.map (eval m · env) = ns.map Value.ofInt := by
  intro ts
  induction ts with
  | nil => intro ns h; simp only [intsOf, Option.some.injEq] at h; subst h; rfl
  | cons t ts ih =>
      intro ns h
      simp only [intsOf] at h
      split at h
      · simp only [Option.map_eq_some_iff] at h
        obtain ⟨rest, hr, rfl⟩ := h
        simp [ih hr]
      · simp at h

theorem asBool_comp_ofBool :
    ((fun v : Value m.carrier => v.asBool) ∘ Value.ofBool) = id := by
  funext b; rfl

theorem sumOf_ofInt (ns : List Int) :
    Head.sumOf m (ns.map Value.ofInt) = ns.foldr (· + ·) 0 := by
  induction ns <;> simp_all [Head.sumOf]

theorem productOf_ofInt (ns : List Int) :
    Head.productOf m (ns.map Value.ofInt) = ns.foldr (· * ·) 1 := by
  induction ns <;> simp_all [Head.productOf]

/-- Working out an application to literals keeps its value. -/
theorem applyToLiterals_value {h : Head} {args : List Term} {r : Term}
    (hr : applyToLiterals h args = some r) : eval m r env = eval m (.app h args) env := by
  unfold applyToLiterals at hr
  split at hr <;> first | (simp at hr; done) | skip
  case h_1 | h_2 | h_3 | h_4 | h_10 | h_11 | h_12 | h_13 | h_14 | h_15 =>
    simp only [Option.some.injEq] at hr; subst hr
    simp
  case h_5 c a b =>
    simp only [Option.some.injEq] at hr; subst hr
    cases c <;> simp
  case h_6 ts =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨bs, hb, rfl⟩ := hr
    simp [map_eval_boolsOf hb, asBool_comp_ofBool]
  case h_7 ts =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨bs, hb, rfl⟩ := hr
    simp [map_eval_boolsOf hb, asBool_comp_ofBool]
  case h_8 ts =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨ns, hn, rfl⟩ := hr
    simp [map_eval_intsOf hn, sumOf_ofInt]
  case h_9 ts =>
    simp only [Option.map_eq_some_iff] at hr
    obtain ⟨ns, hn, rfl⟩ := hr
    simp [map_eval_intsOf hn, productOf_ofInt]

mutual
  /-- Working out constants keeps a term's value. -/
  theorem reduceConstants_value : ∀ t : Term, eval m (reduceConstants t) env = eval m t env
    | .var _ | .bool _ | .int _ | .bind _ _ _ => by simp [reduceConstants]
    | .app h args => by
        simp only [reduceConstants]
        have hargs := reduceConstantsList_value args
        cases hr : applyToLiterals h (reduceConstantsList args) with
        | none => simp [eval, hargs]
        | some r =>
            simp only [Option.getD_some]
            rw [applyToLiterals_value hr]
            simp [eval, hargs]

  theorem reduceConstantsList_value : ∀ ts : List Term,
      evalList m (reduceConstantsList ts) env = evalList m ts env
    | [] => by simp [reduceConstantsList]
    | t :: ts => by
        simp [reduceConstantsList, evalList, reduceConstants_value t,
          reduceConstantsList_value ts]
end

end Lemmas

/-- `t = v`, where `v` is the literal `t` works out to. -/
def evaluate : RuleFn
  | _, [], [t] =>
      match reduceConstants t with
      | .bool b => some (.eq t (.bool b))
      | .int n => some (.eq t (.int n))
      | _ => none
  | _, _, _ => none

theorem evaluate_is_sound : Sound evaluate := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold evaluate at h
  split at h
  · rename_i t
    split at h
    · rename_i b hr
      simp only [Option.some.injEq] at h; subst h
      have := reduceConstants_value (m := m) (env := env) t
      rw [hr] at this
      simpa using this.symm
    · rename_i n hr
      simp only [Option.some.injEq] at h; subst h
      have := reduceConstants_value (m := m) (env := env) t
      rw [hr] at this
      simpa using this.symm
    · simp at h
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
  theorem scalars_differ : ∀ {a b : Term}, areDistinct a b = true →
      ∃ sa sb, eval m a env = .scalar sa ∧ eval m b env = .scalar sb ∧ sa ≠ sb
    | .int x, .int y, h => by
        simp only [areDistinct, bne_iff_ne] at h
        exact ⟨.int x, .int y, by simp, by simp, by simpa using h⟩
    | .bool x, .bool y, h => by
        simp only [areDistinct, bne_iff_ne] at h
        exact ⟨.bool x, .bool y, by simp, by simp, by simpa using h⟩
    | .app h as, .app g bs, hd => by
        simp only [areDistinct] at hd
        split at hd
        · rename_i d c d' c'
          refine ⟨.data c (as.map (eval m · env) |>.map (·.asScalar)),
            .data c' (bs.map (eval m · env) |>.map (·.asScalar)), ?_, ?_, ?_⟩
          · simp [eval, evalList_eq_map, Head.meaning]
          · simp [eval, evalList_eq_map, Head.meaning]
          · simp only [ne_eq, Scalar.data.injEq, not_and]
            simp only [Bool.or_eq_true, bne_iff_ne] at hd
            rcases hd with hd | hd
            · exact fun he => (hd he).elim
            · exact fun _ => list_scalars_differ hd
        · simp at hd
    | .var _, _, h | .bind _ _ _, _, h | .int _, .var _, h | .int _, .bool _, h
    | .int _, .app _ _, h | .int _, .bind _ _ _, h | .bool _, .var _, h | .bool _, .int _, h
    | .bool _, .app _ _, h | .bool _, .bind _ _ _, h | .app _ _, .var _, h | .app _ _, .bool _, h
    | .app _ _, .int _, h | .app _ _, .bind _ _ _, h => by
        simp [areDistinct] at h

  theorem list_scalars_differ : ∀ {as bs : List Term}, areDistinctList as bs = true →
      (as.map (eval m · env)).map (·.asScalar) ≠ (bs.map (eval m · env)).map (·.asScalar)
    | a :: as, b :: bs, h => by
        simp only [areDistinctList, Bool.or_eq_true] at h
        simp only [List.map_cons, ne_eq, List.cons.injEq, not_and]
        rcases h with h | h
        · obtain ⟨sa, sb, ha, hb, hne⟩ := scalars_differ h
          intro he
          rw [ha, hb] at he
          exact (hne (by simpa using he)).elim
        · exact fun _ => list_scalars_differ h
    | [], _, h | _ :: _, [], h => by simp [areDistinctList] at h
end

end Distinct

/-- `a ≠ b` for two different values -/
def distinctValues : RuleFn
  | _, [], [a, b] => if areDistinct a b then some (.not (.eq a b)) else none
  | _, _, _ => none

theorem distinctValues_is_sound : Sound distinctValues := by
  open_rule distinctValues
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i a b hd
    simp only [holds_not, holds_eq]
    obtain ⟨sa, sb, ha, hb, hne⟩ := scalars_differ (m := m) (env := env) hd
    rw [ha, hb]
    simpa using hne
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
  | _, [], [.eq (.app .distinct xs) d] =>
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
