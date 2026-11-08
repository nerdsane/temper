import Checker.Sorts

/-!
# Free variables and substitution

`subst` refuses to capture: where the term being put in would fall under a binder of its own
free variable it gives `none`, so a rule built on it fails instead of changing what the
formula says. `eval_subst` says putting a term in for a variable is the same as evaluating
with the variable standing for that term's value.
-/

namespace Checker

namespace Term

mutual
  /-- Whether `x` occurs free in a term. -/
  def hasFree (x : Var) : Term → Bool
    | .var v => v == x
    | .bool _ | .int _ => false
    | .app _ args => hasFreeList x args
    | .bind _ v body => v != x && hasFree x body

  def hasFreeList (x : Var) : List Term → Bool
    | [] => false
    | t :: ts => hasFree x t || hasFreeList x ts
end

mutual
  /-- Put `r` in for the free occurrences of `x`, or `none` if `r` would be captured. -/
  def subst (x : Var) (r : Term) : Term → Option Term
    | .var v => if v = x then some r else some (.var v)
    | .bool b => some (.bool b)
    | .int n => some (.int n)
    | .app h args => (substList x r args).map (.app h)
    | .bind q v body =>
        if v = x then some (.bind q v body)
        else if hasFree v r then none
        else (subst x r body).map (.bind q v)

  def substList (x : Var) (r : Term) : List Term → Option (List Term)
    | [] => some []
    | t :: ts =>
        match subst x r t, substList x r ts with
        | some t', some ts' => some (t' :: ts')
        | _, _ => none
end

end Term

section Lemmas

variable {sig : Signature} {m : Model sig}

@[simp] theorem Env.set_same (env : Env m) (x : Var) (a : Value m.carrier) :
    env.set x a x = a := by simp [Env.set]

theorem Env.set_other (env : Env m) {x v : Var} (a : Value m.carrier) (h : v ≠ x) :
    env.set x a v = env v := by simp [Env.set, h]

theorem Env.set_twice (env : Env m) (x : Var) (a b : Value m.carrier) :
    (env.set x a).set x b = env.set x b := by
  funext v; by_cases h : v = x <;> simp [Env.set, h]

theorem Env.set_comm (env : Env m) {x y : Var} (h : x ≠ y) (a b : Value m.carrier) :
    (env.set x a).set y b = (env.set y b).set x a := by
  funext v
  by_cases h1 : v = x
  · subst h1; simp [Env.set, h]
  · by_cases h2 : v = y
    · subst h2; simp [Env.set, h1]
    · simp [Env.set, h1, h2]

/-- Giving a variable a value of its sort keeps an environment sorted. -/
theorem Env.Sorted.set {env : Env m} (hEnv : env.Sorted) {x : Var} {a : Value m.carrier}
    (ha : HasSort sig a x.ty) : (env.set x a).Sorted := by
  intro v hv
  by_cases h : v = x
  · subst h; simpa using ha
  · rw [Env.set_other _ _ h]; exact hEnv v hv

theorem eval_bind (q : Binder) (v : Var) (body : Term) (env : Env m) :
    eval m (.bind q v body) env =
      binderMeaning m q v fun x => eval m body (env.set v x) := by
  simp [eval]

theorem choose_congr {α : Type} {p q : α → Prop} (h : p = q) (hp : ∃ a, p a) (hq : ∃ a, q a) :
    Classical.choose hp = Classical.choose hq := by
  subst h; rfl

/-- A binder's meaning depends on its body only at values of the variable's sort. -/
theorem binderMeaning_congr (q : Binder) (x : Var) {f g : Value m.carrier → Value m.carrier}
    (h : ∀ a, HasSort sig a x.ty → f a = g a) : binderMeaning m q x f = binderMeaning m q x g := by
  have hsame : (fun a => HasSort sig a x.ty ∧ (f a).asBool = true) =
      (fun a => HasSort sig a x.ty ∧ (g a).asBool = true) := by
    funext a
    apply propext
    constructor
    · exact fun ⟨hs, hf⟩ => ⟨hs, h a hs ▸ hf⟩
    · exact fun ⟨hs, hg⟩ => ⟨hs, (h a hs).symm ▸ hg⟩
  cases q with
  | forall_ =>
      simp only [binderMeaning]
      congr 2
      apply propext
      exact ⟨fun hf a hs => h a hs ▸ hf a hs, fun hg a hs => (h a hs).symm ▸ hg a hs⟩
  | exists_ =>
      simp only [binderMeaning]
      congr 2
      apply propext
      exact ⟨fun ⟨a, hs, hf⟩ => ⟨a, hs, h a hs ▸ hf⟩, fun ⟨a, hs, hg⟩ => ⟨a, hs, (h a hs).symm ▸ hg⟩⟩
  | choose =>
      simp only [binderMeaning]
      by_cases hw : ∃ a, HasSort sig a x.ty ∧ (f a).asBool = true
      · have hw' : ∃ a, HasSort sig a x.ty ∧ (g a).asBool = true := by
          obtain ⟨a, hs, hf⟩ := hw
          exact ⟨a, hs, h a hs ▸ hf⟩
        rw [dite_eq_left_of_eq_true (eq_true hw), dite_eq_left_of_eq_true (eq_true hw')]
        exact choose_congr hsame hw hw'
      · have hw' : ¬ ∃ a, HasSort sig a x.ty ∧ (g a).asBool = true := by
          rintro ⟨a, hs, hg⟩
          exact hw ⟨a, hs, (h a hs).symm ▸ hg⟩
        rw [dite_eq_right_of_eq_false (eq_false hw), dite_eq_right_of_eq_false (eq_false hw')]

mutual
  /-- The value of a term does not depend on a variable that is not free in it. -/
  theorem eval_set_not_free (x : Var) (a : Value m.carrier) :
      ∀ (t : Term) (env : Env m), Term.hasFree x t = false →
        eval m t (env.set x a) = eval m t env
    | .var v, env, h => by
        simp only [Term.hasFree, beq_eq_false_iff_ne, ne_eq] at h
        simp [Env.set, h]
    | .bool _, _, _ | .int _, _, _ => by simp
    | .app f args, env, h => by
        simp only [Term.hasFree] at h
        simp only [eval, evalList_set_not_free x a args env h]
    | .bind q v body, env, h => by
        simp only [eval_bind]
        congr 1
        funext y
        by_cases hv : v = x
        · subst hv; rw [Env.set_twice]
        · have hne : (v != x) = true := by simpa using hv
          simp only [Term.hasFree, hne, Bool.true_and] at h
          rw [Env.set_comm env (Ne.symm hv)]
          exact eval_set_not_free x a body _ h

  theorem evalList_set_not_free (x : Var) (a : Value m.carrier) :
      ∀ (ts : List Term) (env : Env m), Term.hasFreeList x ts = false →
        evalList m ts (env.set x a) = evalList m ts env
    | [], _, _ => by simp [evalList]
    | t :: ts, env, h => by
        simp only [Term.hasFreeList, Bool.or_eq_false_iff] at h
        simp only [evalList, eval_set_not_free x a t env h.1,
          evalList_set_not_free x a ts env h.2]
end

mutual
  /-- Putting `r` in for `x` is evaluating with `x` standing for the value of `r`. -/
  theorem eval_subst (x : Var) (r : Term) :
      ∀ (t t' : Term) (env : Env m), Term.subst x r t = some t' →
        eval m t' env = eval m t (env.set x (eval m r env))
    | .var v, t', env, h => by
        simp only [Term.subst] at h
        by_cases hv : v = x
        · subst hv; simp at h; subst h; simp
        · simp [hv] at h; subst h; simp [Env.set, hv]
    | .bool _, t', _, h | .int _, t', _, h => by
        simp only [Term.subst, Option.some.injEq] at h; subst h; simp
    | .app f args, t', env, h => by
        simp only [Term.subst, Option.map_eq_some_iff] at h
        obtain ⟨args', hargs, rfl⟩ := h
        simp only [eval, evalList_subst x r args args' env hargs]
    | .bind q v body, t', env, h => by
        simp only [Term.subst] at h
        by_cases hv : v = x
        · simp only [hv, ite_true, Option.some.injEq] at h
          subst h; subst hv
          exact (eval_set_not_free _ _ _ _ (by simp [Term.hasFree])).symm
        · simp only [hv, ite_false] at h
          split at h
          · simp at h
          · rename_i hcap
            simp only [Option.map_eq_some_iff] at h
            obtain ⟨body', hbody, rfl⟩ := h
            simp only [eval_bind]
            congr 1
            funext y
            rw [eval_subst x r body body' _ hbody,
              eval_set_not_free v y r env (by simpa using hcap),
              Env.set_comm env (Ne.symm hv)]

  theorem evalList_subst (x : Var) (r : Term) :
      ∀ (ts ts' : List Term) (env : Env m), Term.substList x r ts = some ts' →
        evalList m ts' env = evalList m ts (env.set x (eval m r env))
    | [], ts', _, h => by
        simp only [Term.substList, Option.some.injEq] at h; subst h; simp [evalList]
    | t :: ts, ts', env, h => by
        simp only [Term.substList] at h
        split at h
        · rename_i t1 ts1 h1 h2
          simp only [Option.some.injEq] at h; subst h
          simp only [evalList, eval_subst x r t t1 env h1, evalList_subst x r ts ts1 env h2]
        · simp at h
end

end Lemmas

end Checker
