import Checker.Proof

/-!
# What the models here are not

A row is only as good as the models it is proved over: with too few of them, a false row proves `Sound`.
Each theorem here is a row that some reading of SMT-LIB's models would let through, shown not sound, so a
change to `Meaning.lean` that brought it back breaks a proof.

- `readsAlike_is_not_sound`: two maps that read alike at every key are one map.
- `sameWrongRead_is_not_sound`: a field read on the wrong constructor may differ per value read.
- `neverBuiltByB_is_not_sound`: a datatype's constructor may hold a map.
- `everyFunctionIsAnArray_is_not_sound`: a model may have fewer arrays than there are functions.

`record_holding_a_map_has_a_model` and `datatype_with_no_finite_value_has_no_model` say which signatures
have models, and so which questions this checker can take.
-/

namespace Checker.Witnesses

open Classical

/-- A theorem that a row is sound for a formula that fails somewhere is false. -/
theorem not_sound_of_fails {rule : RuleFn} (sig : Signature) (args : List Term) (c : Term)
    (hr : rule sig [] args = some c) (hc : sortOf sig c = some .bool) (m : Model sig) (env : Env m)
    (hEnv : env.Sorted) (hfails : ¬ Holds m env c) : ¬ Sound rule :=
  fun hs => hfails (hs sig [] args c hr (by simp) hc m env hEnv (by simp))

/-! ## Maps are extensional -/

/-- **Two maps that read alike at every key of their sort are one map.** -/
theorem maps_that_read_alike_are_one_map {sig : Signature} (m : Model sig)
    {a b : Value m.carrier} {key val : Ty} (ha : m.Sorted a (.map key val))
    (hb : m.Sorted b (.map key val)) (h : ∀ k, KeyHasSort sig k key → a.read k = b.read k) : a = b := by
  cases ha with
  | map _ _ hu =>
      cases hb with
      | map _ _ hu' =>
          congr 1
          funext k
          by_cases hk : KeyHasSort sig k key
          · exact h k hk
          · rw [hu k hk, hu' k hk]

def intMap : Ty := .map .int .int

def mapVarA : Var := ⟨"a", intMap⟩
def mapVarB : Var := ⟨"b", intMap⟩
def keyVar : Var := ⟨"k", .int⟩

/-- Some other map reads as this one does at every key. -/
def otherMapReadsAlike : Term :=
  .exists_ [mapVarB] (.and [
    .not (.eq (.var mapVarB) (.var mapVarA)),
    .forall_ [keyVar] (.eq (.app .select [.var mapVarB, .var keyVar])
      (.app .select [.var mapVarA, .var keyVar]))])

/-- A row that says so. -/
def readsAlike : RuleFn := fun _ _ _ => some otherMapReadsAlike

theorem readsAlike_is_not_sound : ¬ Sound readsAlike := by
  have hw : Signature.wellFormed {} = true := by decide
  let m := Signature.someModel {} hw
  refine not_sound_of_fails {} [] otherMapReadsAlike rfl (by decide) m m.someEnv m.someEnv_sorted ?_
  rw [otherMapReadsAlike, holds_exists]
  rintro ⟨as, has, hh⟩
  simp only [List.map] at has
  cases has with
  | cons hb hnil =>
      cases hnil
      rename_i vb
      simp only [Env.setAll, holds_and, List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp,
        forall_eq, holds_not, holds_eq, eval_var, Env.set_same] at hh
      have hother : (m.someEnv.set mapVarB vb) mapVarA = m.someEnv mapVarA := by
        apply Env.set_other; decide
      rw [hother] at hh
      apply hh.1
      refine maps_that_read_alike_are_one_map m hb (m.someValue_sorted intMap (by decide)) fun k hk => ?_
      have hread := (holds_forall [keyVar] _).1 hh.2 [k.toValue] (.cons hk.toValue .nil)
      simp only [holds_eq, eval_select, eval_var, Env.setAll] at hread
      simpa [Env.set, keyVar, mapVarA, mapVarB, Model.someEnv] using hread

/-! ## A field read on the wrong constructor is any value, per value read -/

/-- `D = A(f : Int) | B | C` -/
def threeWays : Signature where
  datatypes := [("D", [("A", [.int]), ("B", []), ("C", [])])]
  symbols := [("x", [], .data "D"), ("y", [], .data "D")]

theorem threeWays_fields {d c : Name} {i : Nat} {t : Ty}
    (h : (threeWays.fieldsOf d c).bind (·[i]?) = some t) : t = .int := by
  simp only [Option.bind_eq_some_iff] at h
  obtain ⟨tys, hf, hi⟩ := h
  have hmem := mem_ctors_of_fields hf
  simp only [Signature.ctorsOf, threeWays, List.lookup] at hmem
  split at hmem
  · simp only [Option.getD_some, List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at hmem
    rcases hmem with ⟨_, rfl⟩ | ⟨_, rfl⟩ | ⟨_, rfl⟩
    · cases i with
      | zero => simpa using hi.symm
      | succ _ => simp at hi
    · simp at hi
    · simp at hi
  · simp at hmem

theorem threeWays_wellFormed : threeWays.wellFormed = true := by decide

/-- A model where the read differs by the value read, and `x` is `B` and `y` is `C`. -/
noncomputable def threeWaysModel : Model threeWays :=
  { Signature.someModel threeWays threeWays_wellFormed with
    interp := fun f _ => if f = "x" then .data "B" [] else .data "C" []
    interp_sorted := by
      intro f tys r args h _
      have hmem := mem_of_lookup h
      simp only [threeWays, List.mem_cons, List.not_mem_nil, or_false, Prod.mk.injEq] at hmem
      rcases hmem with ⟨rfl, _, rfl⟩ | ⟨rfl, _, rfl⟩
      · simp only [ite_true]; exact .data (tys := []) rfl .nil
      · simp only [show ("y" = "x") = False by decide, ite_false]; exact .data (tys := []) rfl .nil
    wrongField := fun _ _ _ v =>
      match v with
      | .data "B" _ => .int 0
      | _ => .int 1
    wrongField_sorted := by
      intro d c i v t _ hf _
      obtain rfl := threeWays_fields hf
      split <;> exact .int _ }

def isA (t : Term) : Term := .app (.isCtor "D" "A") [t]
def readF (t : Term) : Term := .app (.field "D" "A" 0) [t]
def constX : Term := .app (.symbol "x") []
def constY : Term := .app (.symbol "y") []

/-- A row taking any two reads on the wrong constructor as one value. -/
def sameWrongRead : RuleFn
  | _, [.not (.app (.isCtor "D" "A") [a]), .not (.app (.isCtor "D" "A") [b])], _ =>
      some (.eq (readF a) (readF b))
  | _, _, _ => none

theorem sameWrongRead_is_not_sound : ¬ Sound sameWrongRead := by
  intro hs
  have hsorted (t : Term) (h : sortOf threeWays t = some .bool) : sortOf threeWays t = some .bool := h
  have hbad := hs threeWays [.not (isA constX), .not (isA constY)] [] (.eq (readF constX) (readF constY)) rfl
    (by intro p hp; simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
        rcases hp with rfl | rfl <;> decide)
    (by decide) threeWaysModel threeWaysModel.someEnv threeWaysModel.someEnv_sorted (by
      intro p hp
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hp
      rcases hp with rfl | rfl <;>
        simp [isA, constX, constY, threeWaysModel, Holds, eval, evalList, Head.meaning])
  simp [readF, constX, constY, threeWaysModel, eval, evalList, Head.meaning] at hbad

/-! ## A datatype may hold a map -/

/-- `R = mk(m : Array Int Int)` -/
def recordOfAMap : Signature where
  datatypes := [("R", [("mk", [intMap])])]

/-- `D = a | b(m : Array Int Int)` -/
def maybeAMap : Signature where
  datatypes := [("D", [("a", []), ("b", [intMap])])]

/-- **A record holding a map has a model**, so what is proved of one is not empty. -/
theorem record_holding_a_map_has_a_model : Nonempty (Model recordOfAMap) :=
  Signature.model_exists (by decide)

/-- A row saying nothing is built by the constructor that holds a map. -/
def neverBuiltByB : RuleFn
  | _, _, [t] => some (.not (.app (.isCtor "D" "b") [t]))
  | _, _, _ => none

theorem neverBuiltByB_is_not_sound : ¬ Sound neverBuiltByB := by
  have hw : maybeAMap.wellFormed = true := by decide
  let m := Signature.someModel maybeAMap hw
  let x : Var := ⟨"x", .data "D"⟩
  let held : Value m.carrier := .data "b" [Signature.constantMap (sig := maybeAMap) .int (.int 0)]
  have hheld : m.Sorted held (.data "D") :=
    .data (tys := [intMap]) rfl (.cons (Signature.constantMap_sorted (.int 0)) .nil)
  refine not_sound_of_fails maybeAMap [.var x] (.not (.app (.isCtor "D" "b") [.var x])) rfl (by decide) m
    (m.someEnv.set x held) (m.someEnv_sorted.set hheld) ?_
  simp [Holds, eval, evalList, Head.meaning, held]

/-! ## A datatype needs a finite value -/

/-- `D = mk(next : D)`, which cvc5 and Z3 both refuse. -/
def noFiniteValue : Signature where
  datatypes := [("D", [("mk", [.data "D"])])]

mutual
  theorem no_value_of_noFiniteValue {C : Name → Type} {A : Arrays C} {v : Value C} :
      HasSort noFiniteValue A v (.data "D") → False
    | .data (tys := tys) hf hs => by
        have hmem := mem_ctors_of_fields hf
        simp only [Signature.ctorsOf, noFiniteValue, List.lookup, beq_self_eq_true, Option.getD_some,
          List.mem_singleton, Prod.mk.injEq] at hmem
        obtain ⟨_, rfl⟩ := hmem
        exact no_values_of_noFiniteValue hs

  theorem no_values_of_noFiniteValue {C : Name → Type} {A : Arrays C} {vs : List (Value C)} :
      AllHaveSorts noFiniteValue A vs [.data "D"] → False
    | .cons h _ => no_value_of_noFiniteValue h
end

/-- **A datatype with no finite value has no model**, so theorems about one would be empty. -/
theorem datatype_with_no_finite_value_has_no_model : Model noFiniteValue → False :=
  fun m => no_value_of_noFiniteValue (m.someValue_sorted (.data "D") (by decide))

/-- This checker refuses every proof over such a signature, so nothing is claimed of it. -/
theorem datatype_with_no_finite_value_is_refused (known : List (List Term)) (facts : List Term)
    (commands : List Command) : accepts noFiniteValue known facts commands = false := by
  have : noFiniteValue.wellFormed = false := by decide
  simp [accepts, isQuestion, this]

/-! ## A constructor said twice -/

/-- A datatype with one constructor said twice, which cvc5 and Z3 refuse. -/
def constructorSaidTwice : Signature where
  datatypes := [("D", [("c", []), ("c", [])])]

/-- This checker refuses every proof over such a signature, as the Rust reader does. -/
theorem constructor_said_twice_is_refused (known : List (List Term)) (facts : List Term)
    (commands : List Command) : accepts constructorSaidTwice known facts commands = false := by
  have : constructorSaidTwice.wellFormed = false := by decide
  simp [accepts, isQuestion, this]

/-! ## A model may have fewer arrays than there are functions -/

/-- The arrays of a model where a map from integers to integers holds zero past some key. -/
def almostAllZero : Arrays (fun _ => Unit) := fun key val entries =>
  key = .int → val = .int → ∃ N : Nat, ∀ i : Int, N < i.natAbs → entries (.int i) = .int 0

/-- A model of the empty signature with few arrays. -/
noncomputable def fewArrays : Model {} where
  carrier := fun _ => Unit
  arrays := almostAllZero
  store_is_array := by
    intro key val entries k e harr hk _ hkey hval
    subst hkey; subst hval
    obtain ⟨N, hN⟩ := harr rfl rfl
    cases hk with
    | int j =>
        refine ⟨max N j.natAbs, fun i hi => ?_⟩
        have hne : (Key.int i : Key fun _ => Unit) ≠ Key.int j := by
          intro he
          simp only [Key.int.injEq] at he
          subst he
          omega
        simpa [hne] using hN i (by omega)
  interp := fun _ _ => .ofBool false
  interp_sorted := by intro f tys r args h _; simp [Signature.symbolOf] at h
  someValue := someValueNoData {} fun _ => ()
  someValue_sorted := by
    refine someValueNoData_sorted rfl _ ?_
    intro k v hk hv
    subst hk; subst hv
    exact ⟨0, fun i _ => by simp [someValueNoData, KeyHasSort.int i]⟩
  wrongField := fun _ _ _ _ => .ofBool false
  wrongField_sorted := by
    intro d c i v t _ hf _
    simp [Signature.fieldsOf, Signature.ctorsOf] at hf

/-- There is a map that holds each key at itself. -/
def identityMap : Term :=
  .exists_ [mapVarA] (.forall_ [keyVar] (.eq (.app .select [.var mapVarA, .var keyVar]) (.var keyVar)))

/-- A row that says so, true if every function were an array. -/
def everyFunctionIsAnArray : RuleFn := fun _ _ _ => some identityMap

theorem everyFunctionIsAnArray_is_not_sound : ¬ Sound everyFunctionIsAnArray := by
  refine not_sound_of_fails {} [] identityMap rfl (by decide) fewArrays fewArrays.someEnv
    fewArrays.someEnv_sorted ?_
  rw [identityMap, holds_exists]
  rintro ⟨as, has, hh⟩
  simp only [List.map] at has
  cases has with
  | cons hb hnil =>
      cases hnil
      cases hb with
      | map harr _ _ =>
          obtain ⟨N, hN⟩ := harr rfl rfl
          simp only [Env.setAll] at hh
          have hread := (holds_forall [keyVar] _).1 hh [.int ((N : Int) + 1)] (.cons (.int _) .nil)
          have hzero := hN ((N : Int) + 1) (by omega)
          simp [Env.setAll, Env.set, keyVar, mapVarA, Value.read] at hread
          have hkey : (Value.int ((N : Int) + 1) : Value fewArrays.carrier).asKey =
              Key.int ((N : Int) + 1) := rfl
          rw [hkey] at hread
          have hboth : (Value.int 0 : Value fewArrays.carrier) = .int ((N : Int) + 1) :=
            hzero.symm.trans hread
          simp only [Value.int.injEq] at hboth
          omega

end Checker.Witnesses
