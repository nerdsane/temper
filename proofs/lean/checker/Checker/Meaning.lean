import Checker.Syntax

/-!
# What a term means

A model gives each declared sort a set of elements and each declared symbol a function.
`eval` gives a term its value in a model, and `Holds` says a formula is true there. Every
soundness theorem in this directory is a statement about `Holds`, so this file is what
"the claim holds" means, and a reader should check it against SMT-LIB's meaning.

Evaluation is total: an ill-sorted term gets a meaningless value rather than an error. The
checker sort-checks every formula it accepts (`Sorts.lean`), so a formula it accepts never
falls into those cases.
-/

namespace Checker

open Classical

/-- A value holding no map. `elem` is an element of a declared sort. -/
inductive Scalar (C : Name → Type) where
  | bool (b : Bool)
  | int (n : Int)
  | elem (sort : Name) (x : C sort)
  | data (ctor : Name) (fields : List (Scalar C))

/-- A value: a scalar, or a map from scalars to values, which is a total function as an SMT
array is. -/
inductive Value (C : Name → Type) where
  | scalar (s : Scalar C)
  | map (entries : Scalar C → Value C)

namespace Value

variable {C : Name → Type}

abbrev ofBool (b : Bool) : Value C := .scalar (.bool b)
abbrev ofInt (n : Int) : Value C := .scalar (.int n)

def asBool : Value C → Bool
  | .scalar (.bool b) => b
  | _ => false

def asInt : Value C → Int
  | .scalar (.int n) => n
  | _ => 0

def asScalar : Value C → Scalar C
  | .scalar s => s
  | .map _ => .bool false

def read : Value C → Scalar C → Value C
  | .map entries, k => entries k
  | .scalar _, _ => ofBool false

@[simp] theorem asBool_ofBool (b : Bool) : (ofBool b : Value C).asBool = b := rfl
@[simp] theorem asInt_ofInt (n : Int) : (ofInt n : Value C).asInt = n := rfl
@[simp] theorem asScalar_scalar (s : Scalar C) : (Value.scalar s).asScalar = s := rfl
@[simp] theorem read_map (f : Scalar C → Value C) (k : Scalar C) : (Value.map f).read k = f k := rfl

end Value

/-! ## Which values have which sorts -/

mutual
  inductive ScalarHasSort (sig : Signature) {C : Name → Type} : Scalar C → Ty → Prop
    | bool (b : Bool) : ScalarHasSort sig (.bool b) .bool
    | int (n : Int) : ScalarHasSort sig (.int n) .int
    | elem (s : Name) (x : C s) : sig.sorts.contains s = true →
        ScalarHasSort sig (.elem s x) (.sort s)
    | data {d c : Name} {fs : List (Scalar C)} {tys : List Ty} :
        sig.fieldsOf d c = some tys → ScalarsHaveSorts sig fs tys →
        ScalarHasSort sig (.data c fs) (.data d)
  inductive ScalarsHaveSorts (sig : Signature) {C : Name → Type} :
      List (Scalar C) → List Ty → Prop
    | nil : ScalarsHaveSorts sig [] []
    | cons {s ss t ts} : ScalarHasSort sig s t → ScalarsHaveSorts sig ss ts →
        ScalarsHaveSorts sig (s :: ss) (t :: ts)
end

inductive HasSort (sig : Signature) {C : Name → Type} : Value C → Ty → Prop
  | scalar {s t} : ScalarHasSort sig s t → HasSort sig (.scalar s) t
  | map {entries key val} : (∀ k, ScalarHasSort sig k key → HasSort sig (entries k) val) →
      HasSort sig (.map entries) (.map key val)

inductive AllHaveSorts (sig : Signature) {C : Name → Type} : List (Value C) → List Ty → Prop
  | nil : AllHaveSorts sig [] []
  | cons {v vs t ts} : HasSort sig v t → AllHaveSorts sig vs ts →
      AllHaveSorts sig (v :: vs) (t :: ts)

/-! ## Models -/

/-- A model of a signature. It gives each declared sort its elements and each symbol a
function that respects its declared sorts. `someValue` is the value a `choose` with no
witness, or a field read on the wrong constructor, gets. SMT-LIB's sorts are all non-empty,
so every sort has one. -/
structure Model (sig : Signature) where
  carrier : Name → Type
  interp : Name → List (Value carrier) → Value carrier
  someValue : Ty → Value carrier
  someValue_sorted : ∀ t, sig.declared t = true → HasSort sig (someValue t) t
  interp_sorted : ∀ f tys r args, sig.symbolOf f = some (tys, r) →
    AllHaveSorts sig args tys → HasSort sig (interp f args) r

/-- The values a term's free variables stand for. -/
abbrev Env {sig : Signature} (m : Model sig) := Var → Value m.carrier

def Env.set {sig : Signature} {m : Model sig} (env : Env m) (x : Var) (a : Value m.carrier) :
    Env m := fun v => if v = x then a else env v

/-- Every variable of a declared sort stands for a value of that sort. -/
def Env.Sorted {sig : Signature} {m : Model sig} (env : Env m) : Prop :=
  ∀ v, sig.declared v.ty = true → HasSort sig (env v) v.ty

/-- An environment giving every variable some value of its sort. -/
def Model.someEnv {sig : Signature} (m : Model sig) : Env m := fun v => m.someValue v.ty

theorem Model.someEnv_sorted {sig : Signature} (m : Model sig) : m.someEnv.Sorted :=
  fun _ hv => m.someValue_sorted _ hv

namespace Head

variable {sig : Signature} (m : Model sig)

def sumOf (vs : List (Value m.carrier)) : Int := vs.foldr (fun v acc => v.asInt + acc) 0
def productOf (vs : List (Value m.carrier)) : Int := vs.foldr (fun v acc => v.asInt * acc) 1

/-- The sort of a field, for the value a read on the wrong constructor gets. -/
def fieldSort (sig : Signature) (d c : Name) (i : Nat) : Ty :=
  ((sig.fieldsOf d c).bind (·[i]?)).getD .bool

open Classical in
/-- Whether all these values differ from each other. -/
noncomputable def allDifferent : List (Value m.carrier) → Bool
  | [] => true
  | v :: vs => vs.all (fun w => decide (v ≠ w)) && allDifferent vs

/-- What each head does to the values of its arguments. Any other shape is ill-sorted. -/
noncomputable def meaning : Head → List (Value m.carrier) → Value m.carrier
  | .not, [a] => .ofBool (!a.asBool)
  | .and, vs => .ofBool (vs.all (·.asBool))
  | .or, vs => .ofBool (vs.any (·.asBool))
  | .implies, [a, b] => .ofBool (!a.asBool || b.asBool)
  | .xor, [a, b] => .ofBool (a.asBool != b.asBool)
  | .eq, [a, b] => .ofBool (decide (a = b))
  | .distinct, vs => .ofBool (allDifferent m vs)
  | .purify, [a] => a
  | .ite, [c, a, b] => if c.asBool then a else b
  | .add, vs => .ofInt (sumOf m vs)
  | .sub, [a, b] => .ofInt (a.asInt - b.asInt)
  | .neg, [a] => .ofInt (-a.asInt)
  | .mul, vs => .ofInt (productOf m vs)
  | .lt, [a, b] => .ofBool (decide (a.asInt < b.asInt))
  | .le, [a, b] => .ofBool (decide (a.asInt ≤ b.asInt))
  | .gt, [a, b] => .ofBool (decide (a.asInt > b.asInt))
  | .ge, [a, b] => .ofBool (decide (a.asInt ≥ b.asInt))
  | .select, [a, i] => a.read i.asScalar
  | .store, [a, i, e] => .map fun k => if k = i.asScalar then e else a.read k
  | .symbol f, vs => m.interp f vs
  | .ctor _ c, vs => .scalar (.data c (vs.map (·.asScalar)))
  | .isCtor _ c, [.scalar (.data c' _)] => .ofBool (decide (c' = c))
  | .field d c i, [.scalar (.data c' fs)] =>
      match decide (c' = c), fs[i]? with
      | true, some s => .scalar s
      | _, _ => m.someValue (fieldSort sig d c i)
  | _, _ => .ofBool false

end Head

/-- What a binder does with its body's value at each value of its variable. -/
noncomputable def binderMeaning {sig : Signature} (m : Model sig) :
    Binder → Var → (Value m.carrier → Value m.carrier) → Value m.carrier
  | .forall_, v, f => .ofBool (decide (∀ x, HasSort sig x v.ty → (f x).asBool = true))
  | .exists_, v, f => .ofBool (decide (∃ x, HasSort sig x v.ty ∧ (f x).asBool = true))
  | .choose, v, f =>
      if h : ∃ x, HasSort sig x v.ty ∧ (f x).asBool = true then Classical.choose h
      else m.someValue v.ty

mutual
  /-- The value of a term in a model, given the values of its free variables. -/
  noncomputable def eval {sig : Signature} (m : Model sig) : Term → Env m → Value m.carrier
    | .var v, env => env v
    | .bool b, _ => .ofBool b
    | .int n, _ => .ofInt n
    | .app h args, env => Head.meaning m h (evalList m args env)
    | .bind q v body, env => binderMeaning m q v fun x => eval m body (env.set v x)

  noncomputable def evalList {sig : Signature} (m : Model sig) :
      List Term → Env m → List (Value m.carrier)
    | [], _ => []
    | t :: ts, env => eval m t env :: evalList m ts env
end

/-- A formula is true in a model. This is what "the claim holds" means. -/
def Holds {sig : Signature} (m : Model sig) (env : Env m) (t : Term) : Prop :=
  (eval m t env).asBool = true

/-! ## Evaluating the common shapes -/

section Evaluating

variable {sig : Signature} {m : Model sig} {env : Env m}

theorem evalList_eq_map (ts : List Term) : evalList m ts env = ts.map (eval m · env) := by
  induction ts with
  | nil => simp [evalList]
  | cons t ts ih => simp [evalList, ih]

@[simp] theorem eval_var (v : Var) : eval m (.var v) env = env v := by simp [eval]
@[simp] theorem eval_bool (b : Bool) : eval m (.bool b) env = .ofBool b := by simp [eval]
@[simp] theorem eval_int (n : Int) : eval m (.int n) env = .ofInt n := by simp [eval]
@[simp] theorem eval_not (a : Term) :
    eval m (.not a) env = .ofBool (!(eval m a env).asBool) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_implies (a b : Term) : eval m (.implies a b) env =
    .ofBool (!(eval m a env).asBool || (eval m b env).asBool) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_xor (a b : Term) : eval m (.xor a b) env =
    .ofBool ((eval m a env).asBool != (eval m b env).asBool) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_eq (a b : Term) :
    eval m (.eq a b) env = .ofBool (decide (eval m a env = eval m b env)) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_distinct (ts : List Term) : eval m (.app .distinct ts) env =
    .ofBool (Head.allDifferent m (ts.map (eval m · env))) := by
  simp [eval, evalList_eq_map, Head.meaning]
@[simp] theorem eval_purify (t : Term) : eval m (.purify t) env = eval m t env := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_ite (c a b : Term) : eval m (.ite c a b) env =
    if (eval m c env).asBool then eval m a env else eval m b env := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_sub (a b : Term) :
    eval m (.sub a b) env = .ofInt ((eval m a env).asInt - (eval m b env).asInt) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_lt (a b : Term) : eval m (.lt a b) env =
    .ofBool (decide ((eval m a env).asInt < (eval m b env).asInt)) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_le (a b : Term) : eval m (.le a b) env =
    .ofBool (decide ((eval m a env).asInt ≤ (eval m b env).asInt)) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_gt (a b : Term) : eval m (.gt a b) env =
    .ofBool (decide ((eval m a env).asInt > (eval m b env).asInt)) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_ge (a b : Term) : eval m (.ge a b) env =
    .ofBool (decide ((eval m a env).asInt ≥ (eval m b env).asInt)) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_neg (a : Term) :
    eval m (.app .neg [a]) env = .ofInt (-(eval m a env).asInt) := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_select (a i : Term) : eval m (.app .select [a, i]) env =
    (eval m a env).read (eval m i env).asScalar := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_store (a i e : Term) : eval m (.app .store [a, i, e]) env =
    .map fun k => if k = (eval m i env).asScalar then eval m e env else (eval m a env).read k := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_and (fs : List Term) :
    eval m (.and fs) env = .ofBool ((fs.map (eval m · env)).all (·.asBool)) := by
  simp [eval, evalList_eq_map, Head.meaning]
@[simp] theorem eval_or (fs : List Term) :
    eval m (.or fs) env = .ofBool ((fs.map (eval m · env)).any (·.asBool)) := by
  simp [eval, evalList_eq_map, Head.meaning]
@[simp] theorem eval_add (ts : List Term) :
    eval m (.add ts) env = .ofInt (Head.sumOf m (ts.map (eval m · env))) := by
  simp [eval, evalList_eq_map, Head.meaning]
@[simp] theorem eval_mul (ts : List Term) :
    eval m (.mul ts) env = .ofInt (Head.productOf m (ts.map (eval m · env))) := by
  simp [eval, evalList_eq_map, Head.meaning]

@[simp] theorem eval_symbol (f : Name) (args : List Term) :
    eval m (.app (.symbol f) args) env = m.interp f (args.map (eval m · env)) := by
  simp [eval, evalList_eq_map, Head.meaning]

/-! ## When the common shapes hold -/

@[simp] theorem holds_var (v : Var) : Holds m env (.var v) ↔ (env v).asBool = true := by simp [Holds]
@[simp] theorem holds_bool (b : Bool) : Holds m env (.bool b) ↔ b = true := by simp [Holds]
@[simp] theorem holds_not (a : Term) : Holds m env (.not a) ↔ ¬ Holds m env a := by
  simp [Holds]
@[simp] theorem holds_and (fs : List Term) :
    Holds m env (.and fs) ↔ ∀ f ∈ fs, Holds m env f := by simp [Holds]
@[simp] theorem holds_or (fs : List Term) :
    Holds m env (.or fs) ↔ ∃ f ∈ fs, Holds m env f := by simp [Holds]
@[simp] theorem holds_implies (a b : Term) :
    Holds m env (.implies a b) ↔ (Holds m env a → Holds m env b) := by
  simp only [Holds, eval_implies, Value.asBool_ofBool]
  cases (eval m a env).asBool <;> simp
@[simp] theorem holds_xor (a b : Term) :
    Holds m env (.xor a b) ↔ ¬ (Holds m env a ↔ Holds m env b) := by
  simp only [Holds, eval_xor, Value.asBool_ofBool]
  cases (eval m a env).asBool <;> cases (eval m b env).asBool <;> simp
@[simp] theorem holds_eq (a b : Term) :
    Holds m env (.eq a b) ↔ eval m a env = eval m b env := by simp [Holds]
theorem holds_ite (c a b : Term) : Holds m env (.ite c a b) ↔
    (Holds m env c ∧ Holds m env a) ∨ (¬ Holds m env c ∧ Holds m env b) := by
  simp only [Holds, eval_ite]
  by_cases h : (eval m c env).asBool = true <;> simp [h]
@[simp] theorem holds_lt (a b : Term) :
    Holds m env (.lt a b) ↔ (eval m a env).asInt < (eval m b env).asInt := by simp [Holds]
@[simp] theorem holds_le (a b : Term) :
    Holds m env (.le a b) ↔ (eval m a env).asInt ≤ (eval m b env).asInt := by simp [Holds]
@[simp] theorem holds_gt (a b : Term) :
    Holds m env (.gt a b) ↔ (eval m a env).asInt > (eval m b env).asInt := by simp [Holds]
@[simp] theorem holds_ge (a b : Term) :
    Holds m env (.ge a b) ↔ (eval m a env).asInt ≥ (eval m b env).asInt := by simp [Holds]
theorem holds_forall (v : Var) (body : Term) : Holds m env (.forall_ v body) ↔
    ∀ x, HasSort sig x v.ty → Holds m (env.set v x) body := by
  simp [Holds, eval, binderMeaning]
theorem holds_exists (v : Var) (body : Term) : Holds m env (.exists_ v body) ↔
    ∃ x, HasSort sig x v.ty ∧ Holds m (env.set v x) body := by
  simp [Holds, eval, binderMeaning]

/-! ## Formulas that are always Booleans -/

/-- A formula whose value is a Boolean whatever is inside it, sorted or not. -/
def alwaysBool : Term → Bool
  | .bool _ => true
  | .app .not _ | .app .and _ | .app .or _ | .app .implies _ | .app .xor _ | .app .eq _
  | .app .distinct _ | .app .lt _ | .app .le _ | .app .gt _ | .app .ge _ => true
  | .bind .forall_ _ _ | .bind .exists_ _ _ => true
  | _ => false

theorem eval_alwaysBool {t : Term} (h : alwaysBool t = true) :
    eval m t env = .ofBool (eval m t env).asBool := by
  unfold alwaysBool at h
  split at h <;> first | (simp at h; done) | skip
  all_goals simp only [eval, binderMeaning, Value.asBool_ofBool]
  all_goals
    rename_i args
    generalize evalList m args env = vs
    rcases vs with _ | ⟨a, _ | ⟨b, _ | ⟨c, rest⟩⟩⟩ <;> simp [Head.meaning]

/-- Two always-Boolean formulas are equal when they hold together. -/
theorem holds_eq_of_iff {a b : Term} (ha : alwaysBool a = true) (hb : alwaysBool b = true)
    (h : Holds m env a ↔ Holds m env b) : Holds m env (.eq a b) := by
  rw [holds_eq, eval_alwaysBool ha, eval_alwaysBool hb]
  simp only [Holds] at h
  cases h1 : (eval m a env).asBool <;> cases h2 : (eval m b env).asBool <;> simp_all

end Evaluating

end Checker
