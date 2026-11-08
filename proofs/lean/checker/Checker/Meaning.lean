import Checker.Syntax

/-!
# What a term means

A model gives each declared sort a set of elements, each declared symbol a function, and each map sort
the functions that are arrays of it. `eval` gives a term its value in a model, and `Holds` says a
formula is true there. Every soundness theorem in this directory is a statement about `Holds`, so this
file is what "the claim holds" means, and a reader should check it against SMT-LIB's meaning. The models
here are meant to be SMT-LIB's, no fewer and no more:

- a map sort is any set of functions from its keys to its values that is closed under `store`, as
  ArraysEx says, and two maps that read alike at every key are one map, so `=` on maps is extensional;
- a read of a field on the wrong constructor is any value of the field's sort, chosen per value read;
- a datatype's values are its constructors over values of their fields' sorts, a map included, built
  finitely;
- every declared sort has a value.

Evaluation is total: an ill-sorted term gets a meaningless value rather than an error. The
checker sort-checks every formula it accepts (`Sorts.lean`), so a formula it accepts never
falls into those cases.
-/

namespace Checker

open Classical

/-- A value holding no map, which is what can key a map. `elem` is an element of a declared sort. -/
inductive Key (C : Name → Type) where
  | bool (b : Bool)
  | int (n : Int)
  | elem (sort : Name) (x : C sort)
  | data (ctor : Name) (fields : List (Key C))

/-- A value: `data` is a constructor over its fields' values, and `map` is a function from keys. -/
inductive Value (C : Name → Type) where
  | bool (b : Bool)
  | int (n : Int)
  | elem (sort : Name) (x : C sort)
  | data (ctor : Name) (fields : List (Value C))
  | map (entries : Key C → Value C)

namespace Value

variable {C : Name → Type}

abbrev ofBool (b : Bool) : Value C := .bool b
abbrev ofInt (n : Int) : Value C := .int n

/-- What a map holds at a key not of its key sort, one value so that it can't tell two maps apart. -/
abbrev unread : Value C := .bool false

def asBool : Value C → Bool
  | .bool b => b
  | _ => false

def asInt : Value C → Int
  | .int n => n
  | _ => 0

def read : Value C → Key C → Value C
  | .map entries, k => entries k
  | _, _ => unread

mutual
  /-- A value as a key. A value holding a map is no key, and the sort check keeps it out. -/
  def asKey : Value C → Key C
    | .bool b => .bool b
    | .int n => .int n
    | .elem s x => .elem s x
    | .data c fs => .data c (asKeys fs)
    | .map _ => .bool false

  def asKeys : List (Value C) → List (Key C)
    | [] => []
    | v :: vs => asKey v :: asKeys vs
end

@[simp] theorem asBool_ofBool (b : Bool) : (ofBool b : Value C).asBool = b := rfl
@[simp] theorem asInt_ofInt (n : Int) : (ofInt n : Value C).asInt = n := rfl
@[simp] theorem read_map (f : Key C → Value C) (k : Key C) : (Value.map f).read k = f k := rfl

end Value

namespace Key

variable {C : Name → Type}

mutual
  /-- A key as the value it is. -/
  def toValue : Key C → Value C
    | .bool b => .bool b
    | .int n => .int n
    | .elem s x => .elem s x
    | .data c fs => .data c (toValues fs)

  def toValues : List (Key C) → List (Value C)
    | [] => []
    | k :: ks => toValue k :: toValues ks
end

mutual
  @[simp] theorem asKey_toValue : ∀ k : Key C, (toValue k).asKey = k
    | .bool _ | .int _ | .elem _ _ => rfl
    | .data c fs => by simp [toValue, Value.asKey, asKeys_toValues fs]

  @[simp] theorem asKeys_toValues : ∀ ks : List (Key C), Value.asKeys (toValues ks) = ks
    | [] => rfl
    | k :: ks => by simp [toValues, Value.asKeys, asKey_toValue k, asKeys_toValues ks]
end

end Key

/-! ## Which values have which sorts -/

mutual
  /-- A key's sort. No key has a map sort, or the sort of a datatype every constructor of which holds
  a map, which is why the sort check won't key a map by one. -/
  inductive KeyHasSort (sig : Signature) {C : Name → Type} : Key C → Ty → Prop
    | bool (b : Bool) : KeyHasSort sig (.bool b) .bool
    | int (n : Int) : KeyHasSort sig (.int n) .int
    | elem (s : Name) (x : C s) : sig.sorts.contains s = true →
        KeyHasSort sig (.elem s x) (.sort s)
    | data {d c : Name} {fs : List (Key C)} {tys : List Ty} :
        sig.fieldsOf d c = some tys → KeysHaveSorts sig fs tys →
        KeyHasSort sig (.data c fs) (.data d)

  inductive KeysHaveSorts (sig : Signature) {C : Name → Type} : List (Key C) → List Ty → Prop
    | nil : KeysHaveSorts sig [] []
    | cons {k ks t ts} : KeyHasSort sig k t → KeysHaveSorts sig ks ts →
        KeysHaveSorts sig (k :: ks) (t :: ts)
end

/-- Which functions from keys to values a model takes as the arrays of a key sort and a value sort. -/
abbrev Arrays (C : Name → Type) := Ty → Ty → (Key C → Value C) → Prop

mutual
  /-- A value's sort. A map holds a value of its value sort at each key of its key sort and `unread`
  at any other, so two maps that read alike at every key of their sort are the same map. -/
  inductive HasSort (sig : Signature) {C : Name → Type} (arrays : Arrays C) : Value C → Ty → Prop
    | bool (b : Bool) : HasSort sig arrays (.bool b) .bool
    | int (n : Int) : HasSort sig arrays (.int n) .int
    | elem (s : Name) (x : C s) : sig.sorts.contains s = true →
        HasSort sig arrays (.elem s x) (.sort s)
    | data {d c : Name} {vs : List (Value C)} {tys : List Ty} :
        sig.fieldsOf d c = some tys → AllHaveSorts sig arrays vs tys →
        HasSort sig arrays (.data c vs) (.data d)
    | map {entries : Key C → Value C} {key val : Ty} : arrays key val entries →
        (∀ k, KeyHasSort sig k key → HasSort sig arrays (entries k) val) →
        (∀ k, ¬ KeyHasSort sig k key → entries k = .unread) →
        HasSort sig arrays (.map entries) (.map key val)

  inductive AllHaveSorts (sig : Signature) {C : Name → Type} (arrays : Arrays C) :
      List (Value C) → List Ty → Prop
    | nil : AllHaveSorts sig arrays [] []
    | cons {v vs t ts} : HasSort sig arrays v t → AllHaveSorts sig arrays vs ts →
        AllHaveSorts sig arrays (v :: vs) (t :: ts)
end

/-! ## Models -/

/-- A model of a signature. It gives each declared sort its elements, each map sort its arrays and
each symbol a function that respects its declared sorts. `wrongField` is what a field read on a value
built by another constructor gets, per value, as SMT-LIB leaves it open. `someValue` is what a witness
of a `forall` that holds gets. SMT-LIB's sorts are all non-empty, so every sort has one. -/
structure Model (sig : Signature) where
  carrier : Name → Type
  arrays : Arrays carrier
  store_is_array : ∀ key val entries (k : Key carrier) (e : Value carrier),
    arrays key val entries → KeyHasSort sig k key → HasSort sig arrays e val →
    arrays key val (fun x => if x = k then e else entries x)
  interp : Name → List (Value carrier) → Value carrier
  interp_sorted : ∀ f tys r args, sig.symbolOf f = some (tys, r) →
    AllHaveSorts sig arrays args tys → HasSort sig arrays (interp f args) r
  someValue : Ty → Value carrier
  someValue_sorted : ∀ t, sig.declared t = true → HasSort sig arrays (someValue t) t
  wrongField : Name → Name → Nat → Value carrier → Value carrier
  wrongField_sorted : ∀ d c i v t, HasSort sig arrays v (.data d) →
    (sig.fieldsOf d c).bind (·[i]?) = some t → sig.declared t = true →
    HasSort sig arrays (wrongField d c i v) t

/-- A value of this sort, in this model. -/
abbrev Model.Sorted {sig : Signature} (m : Model sig) (v : Value m.carrier) (t : Ty) : Prop :=
  HasSort sig m.arrays v t

/-- A list of values of these sorts, in this model. -/
abbrev Model.AllSorted {sig : Signature} (m : Model sig) (vs : List (Value m.carrier))
    (ts : List Ty) : Prop :=
  AllHaveSorts sig m.arrays vs ts

/-- The values a term's free variables stand for. -/
abbrev Env {sig : Signature} (m : Model sig) := Var → Value m.carrier

def Env.set {sig : Signature} {m : Model sig} (env : Env m) (x : Var) (a : Value m.carrier) :
    Env m := fun v => if v = x then a else env v

/-- Gives each variable the value at its place. -/
def Env.setAll {sig : Signature} {m : Model sig} (env : Env m) :
    List Var → List (Value m.carrier) → Env m
  | v :: vs, a :: as => (Env.setAll env vs as).set v a
  | _, _ => env

/-- Every variable of a declared sort stands for a value of that sort. -/
def Env.Sorted {sig : Signature} {m : Model sig} (env : Env m) : Prop :=
  ∀ v, sig.declared v.ty = true → m.Sorted (env v) v.ty

/-- An environment giving every variable some value of its sort. -/
def Model.someEnv {sig : Signature} (m : Model sig) : Env m := fun v => m.someValue v.ty

theorem Model.someEnv_sorted {sig : Signature} (m : Model sig) : m.someEnv.Sorted :=
  fun _ hv => m.someValue_sorted _ hv

namespace Head

variable {sig : Signature} (m : Model sig)

def sumOf (vs : List (Value m.carrier)) : Int := vs.foldr (fun v acc => v.asInt + acc) 0
def productOf (vs : List (Value m.carrier)) : Int := vs.foldr (fun v acc => v.asInt * acc) 1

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
  | .select, [a, i] => a.read i.asKey
  | .store, [a, i, e] => .map fun k => if k = i.asKey then e else a.read k
  | .symbol f, vs => m.interp f vs
  | .ctor _ c, vs => .data c vs
  | .isCtor _ c, [.data k _] => .ofBool (decide (k = c))
  | .field d c i, [.data k fs] =>
      if k = c then (fs[i]?).getD (m.wrongField d c i (.data k fs))
      else m.wrongField d c i (.data k fs)
  | _, _ => .ofBool false

end Head

/-- What a quantifier does with its body's value at each list of values for its variables. -/
noncomputable def quantMeaning {sig : Signature} (m : Model sig) :
    Quantifier → List Var → (List (Value m.carrier) → Value m.carrier) → Value m.carrier
  | .forall_, vs, f =>
      .ofBool (decide (∀ as, m.AllSorted as (vs.map (·.ty)) → (f as).asBool = true))
  | .exists_, vs, f =>
      .ofBool (decide (∃ as, m.AllSorted as (vs.map (·.ty)) ∧ (f as).asBool = true))

/-- What the `i`th witness of `∀ vs. f` stands for: its place in one list of values that makes `f`
false, if there is one, and otherwise some value of its sort. -/
noncomputable def witnessMeaning {sig : Signature} (m : Model sig) (vs : List Var)
    (f : List (Value m.carrier) → Value m.carrier) (i : Nat) : Value m.carrier :=
  let otherwise := m.someValue ((vs[i]?.map (·.ty)).getD .bool)
  if h : ∃ as, m.AllSorted as (vs.map (·.ty)) ∧ (f as).asBool = false then
    (Classical.choose h)[i]?.getD otherwise
  else otherwise

mutual
  /-- The value of a term in a model, given the values of its free variables. A witness is of a closed
  formula, so what the variables hold can't change it. -/
  noncomputable def eval {sig : Signature} (m : Model sig) : Term → Env m → Value m.carrier
    | .var v, env => env v
    | .bool b, _ => .ofBool b
    | .int n, _ => .ofInt n
    | .app h args, env => Head.meaning m h (evalList m args env)
    | .quant q vs body, env => quantMeaning m q vs fun as => eval m body (env.setAll vs as)
    | .witness (.quant .forall_ vs body) i, _ =>
        witnessMeaning m vs (fun as => eval m body (m.someEnv.setAll vs as)) i
    | .witness _ _, _ => .ofBool false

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
    (eval m a env).read (eval m i env).asKey := by
  simp [eval, evalList, Head.meaning]
@[simp] theorem eval_store (a i e : Term) : eval m (.app .store [a, i, e]) env =
    .map fun k => if k = (eval m i env).asKey then eval m e env else (eval m a env).read k := by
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
theorem holds_forall (vs : List Var) (body : Term) : Holds m env (.forall_ vs body) ↔
    ∀ as, m.AllSorted as (vs.map (·.ty)) → Holds m (env.setAll vs as) body := by
  simp [Holds, eval, quantMeaning]
theorem holds_exists (vs : List Var) (body : Term) : Holds m env (.exists_ vs body) ↔
    ∃ as, m.AllSorted as (vs.map (·.ty)) ∧ Holds m (env.setAll vs as) body := by
  simp [Holds, eval, quantMeaning]

/-! ## Formulas that are always Booleans -/

/-- A formula whose value is a Boolean whatever is inside it, sorted or not. -/
def alwaysBool : Term → Bool
  | .bool _ => true
  | .app .not _ | .app .and _ | .app .or _ | .app .implies _ | .app .xor _ | .app .eq _
  | .app .distinct _ | .app .lt _ | .app .le _ | .app .gt _ | .app .ge _ => true
  | .quant _ _ _ => true
  | _ => false

theorem eval_alwaysBool {t : Term} (h : alwaysBool t = true) :
    eval m t env = .ofBool (eval m t env).asBool := by
  cases t with
  | var | int | witness => simp [alwaysBool] at h
  | bool b => simp
  | quant q vs body => cases q <;> simp [eval, quantMeaning]
  | app f args =>
      simp only [eval]
      generalize evalList m args env = vs
      cases f <;> simp [alwaysBool] at h <;>
        rcases vs with _ | ⟨a, _ | ⟨b, _ | ⟨c, rest⟩⟩⟩ <;> simp [Head.meaning]

/-- Two always-Boolean formulas are equal when they hold together. -/
theorem holds_eq_of_iff {a b : Term} (ha : alwaysBool a = true) (hb : alwaysBool b = true)
    (h : Holds m env a ↔ Holds m env b) : Holds m env (.eq a b) := by
  rw [holds_eq, eval_alwaysBool ha, eval_alwaysBool hb]
  simp only [Holds] at h
  cases h1 : (eval m a env).asBool <;> cases h2 : (eval m b env).asBool <;> simp_all

end Evaluating

end Checker
