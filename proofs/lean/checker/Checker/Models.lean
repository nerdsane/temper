import Checker.Substitution

/-!
# Every signature Lean's checker takes has a model

If a signature had no model, every theorem about its models would be empty, and a proof over it would
claim nothing and be refused by nothing. `wellFormed` is what Lean's checker asks of a signature, and
`model_exists` says it is enough. It holds for a record holding a map, and fails for a datatype with no
finite value, which cvc5 and Z3 refuse too. This is a model of the declarations and not of a question's
facts, and it says nothing of the Rust reader, which `both/signatures.txt` holds to the same signatures.
-/

namespace Checker

open Classical

namespace Signature

variable {sig : Signature}

/-- The elements every sort has in the model built here. -/
abbrev OneElement : Name → Type := fun _ => Unit

/-- In the model built here every function is an array. -/
abbrev AllFunctions : Arrays OneElement := fun _ _ _ => True

/-- A map holding one value at every key of its sort. -/
noncomputable def constantMap (key : Ty) (v : Value OneElement) : Value OneElement :=
  .map fun k => if KeyHasSort sig k key then v else .unread

theorem constantMap_sorted {key val : Ty} {v : Value OneElement}
    (hv : HasSort sig AllFunctions v val) :
    HasSort sig AllFunctions (constantMap (sig := sig) key v) (.map key val) := by
  refine .map trivial (fun k hk => ?_) (fun k hk => ?_)
  · simpa [hk] using hv
  · simp [hk]

/-- A list of values, one for each of these sorts, if each sort has one. -/
theorem exists_allHaveSorts : ∀ {tys : List Ty},
    (∀ t ∈ tys, ∃ v : Value OneElement, HasSort sig AllFunctions v t) →
    ∃ vs, AllHaveSorts sig AllFunctions vs tys
  | [], _ => ⟨[], .nil⟩
  | t :: ts, h => by
      simp only [List.mem_cons, forall_eq_or_imp] at h
      obtain ⟨v, hv⟩ := h.1
      obtain ⟨vs, hvs⟩ := exists_allHaveSorts h.2
      exact ⟨v :: vs, .cons hv hvs⟩

/-- A sort has a value, given which datatypes do. -/
theorem value_of_hasValueGiven {known : List Name}
    (hk : ∀ d ∈ known, ∃ v : Value OneElement, HasSort sig AllFunctions v (.data d)) :
    ∀ t, sig.hasValueGiven known t = true → ∃ v : Value OneElement, HasSort sig AllFunctions v t
  | .bool, _ => ⟨.bool false, .bool _⟩
  | .int, _ => ⟨.int 0, .int _⟩
  | .sort n, h => ⟨.elem n (), @HasSort.elem sig OneElement AllFunctions n () (by simpa [hasValueGiven] using h)⟩
  | .data d, h => hk d (by simpa [hasValueGiven] using h)
  | .map k v, h => by
      simp only [hasValueGiven] at h
      obtain ⟨w, hw⟩ := value_of_hasValueGiven hk v h
      exact ⟨constantMap k w, constantMap_sorted hw⟩

/-- Every datatype the search finds has a value. -/
theorem value_of_valuesGrow : ∀ (n : Nat), ∀ d ∈ Nat.repeat sig.valuesGrow n [],
    ∃ v : Value OneElement, HasSort sig AllFunctions v (.data d)
  | 0, d, h => by simp [Nat.repeat] at h
  | n + 1, d, h => by
      simp only [Nat.repeat, valuesGrow, List.mem_filter, List.any_eq_true, Bool.and_eq_true,
        beq_iff_eq, List.all_eq_true] at h
      obtain ⟨_, c, _, hf, hall⟩ := h
      obtain ⟨vs, hvs⟩ := exists_allHaveSorts fun t ht =>
        value_of_hasValueGiven (value_of_valuesGrow n) t (hall t ht)
      exact ⟨.data c.1 vs, .data hf hvs⟩

/-- A name with constructors is one of the datatypes. -/
theorem mem_datatypes_of_ctors {d : Name} (h : (sig.ctorsOf d).isEmpty = false) :
    ∃ e ∈ sig.datatypes, e.1 = d := by
  simp only [ctorsOf] at h
  cases hl : sig.datatypes.lookup d with
  | none => simp [hl] at h
  | some ctors =>
      have hmem := mem_of_lookup hl
      exact ⟨_, hmem, rfl⟩

/-- In a well-formed signature every declared sort has a value. -/
theorem value_of_declared (hw : sig.wellFormed = true) :
    ∀ t, sig.declared t = true → ∃ v : Value OneElement, HasSort sig AllFunctions v t
  | .bool, _ => ⟨.bool false, .bool _⟩
  | .int, _ => ⟨.int 0, .int _⟩
  | .sort n, h => ⟨.elem n (), @HasSort.elem sig OneElement AllFunctions n () (by simpa [declared] using h)⟩
  | .data d, h => by
      simp only [wellFormed, Bool.and_eq_true, List.all_eq_true] at hw
      simp only [declared, Bool.not_eq_true'] at h
      obtain ⟨e, he, rfl⟩ := mem_datatypes_of_ctors h
      have := (hw.1 e he).1.1.2
      exact value_of_valuesGrow _ _ (by simpa [datatypesWithValues] using this)
  | .map k v, h => by
      simp only [declared, Bool.and_eq_true] at h
      obtain ⟨w, hw'⟩ := value_of_declared hw v h.2
      exact ⟨constantMap k w, constantMap_sorted hw'⟩

/-- A value of this sort if it has one. -/
noncomputable def valueOf (sig : Signature) (t : Ty) : Value OneElement :=
  if h : ∃ v : Value OneElement, HasSort sig AllFunctions v t then Classical.choose h else .bool false

theorem valueOf_sorted (hw : sig.wellFormed = true) {t : Ty} (ht : sig.declared t = true) :
    HasSort sig AllFunctions (sig.valueOf t) t := by
  have h := value_of_declared hw t ht
  simp only [valueOf, h, dite_true]
  exact Classical.choose_spec h

/-- In a well-formed signature every symbol's result has a declared sort. -/
theorem declared_of_symbol (hw : sig.wellFormed = true) {f : Name} {tys : List Ty} {r : Ty}
    (hf : sig.symbolOf f = some (tys, r)) : sig.declared r = true := by
  have hmem := mem_of_lookup hf
  simp only [wellFormed, Bool.and_eq_true, List.all_eq_true] at hw
  exact (hw.2 _ hmem).2

/-- A model of a well-formed signature: one element to a sort, and every function an array. -/
noncomputable def someModel (sig : Signature) (hw : sig.wellFormed = true) : Model sig where
  carrier := OneElement
  arrays := AllFunctions
  store_is_array := fun _ _ _ _ _ _ _ _ => trivial
  interp := fun f _ => sig.valueOf ((sig.symbolOf f).map (·.2) |>.getD .bool)
  interp_sorted := by
    intro f tys r args hf _
    simp only [hf, Option.map_some, Option.getD_some]
    exact valueOf_sorted hw (declared_of_symbol hw hf)
  someValue := sig.valueOf
  someValue_sorted := fun _ ht => valueOf_sorted hw ht
  wrongField := fun d c i _ => sig.valueOf (((sig.fieldsOf d c).bind (·[i]?)).getD .bool)
  wrongField_sorted := by
    intro d c i v t _ hf hdecl
    simp only [hf, Option.getD_some]
    exact valueOf_sorted hw hdecl

/-- **A signature Lean's checker takes has a model.** -/
theorem model_exists (hw : sig.wellFormed = true) : Nonempty (Model sig) := ⟨sig.someModel hw⟩

end Signature

/-- A value for each sort, in a signature with no datatypes, from an element of each declared sort. -/
noncomputable def someValueNoData (sig : Signature) {C : Name → Type} (elem : ∀ s, C s) : Ty → Value C
  | .bool => .ofBool false
  | .int => .ofInt 0
  | .sort s => .elem s (elem s)
  | .data _ => .ofBool false
  | .map k v => .map fun key => if KeyHasSort sig key k then someValueNoData sig elem v else .unread

theorem someValueNoData_sorted {sig : Signature} (hd : sig.datatypes = []) {C : Name → Type}
    (elem : ∀ s, C s) {A : Arrays C}
    (hA : ∀ k v, A k v fun key => if KeyHasSort sig key k then someValueNoData sig elem v else .unread) :
    ∀ t, sig.declared t = true → HasSort sig A (someValueNoData sig elem t) t
  | .bool, _ => .bool _
  | .int, _ => .int _
  | .sort s, h => .elem s _ (by simpa [Signature.declared] using h)
  | .data d, h => by simp [Signature.declared, Signature.ctorsOf, hd] at h
  | .map k v, h => by
      simp only [Signature.declared, Bool.and_eq_true] at h
      refine .map (hA k v) (fun x hx => ?_) (fun x hx => ?_)
      · simpa [hx] using someValueNoData_sorted hd elem hA v h.2
      · simp [hx]

/-- A model of a signature with no datatypes, from each sort's elements and each symbol's meaning. -/
noncomputable abbrev noDataModel (sig : Signature) (hd : sig.datatypes = []) (C : Name → Type)
    (elem : ∀ s, C s) (interp : Name → List (Value C) → Value C)
    (hinterp : ∀ f tys r args, sig.symbolOf f = some (tys, r) →
      AllHaveSorts sig (fun _ _ _ => True) args tys →
      HasSort sig (fun _ _ _ => True) (interp f args) r) : Model sig where
  carrier := C
  arrays := fun _ _ _ => True
  store_is_array := fun _ _ _ _ _ _ _ _ => trivial
  interp := interp
  interp_sorted := hinterp
  someValue := someValueNoData sig elem
  someValue_sorted := someValueNoData_sorted hd elem (fun _ _ => trivial)
  wrongField := fun _ _ _ _ => .ofBool false
  wrongField_sorted := by
    intro d c i v t _ hf _
    simp [Signature.fieldsOf, Signature.ctorsOf, hd] at hf

end Checker
