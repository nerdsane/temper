import Link.Print

/-!
# An accepted proof means the question is valid, and so the rule holds

`accepted_proof_means_the_question_is_valid` is the step neither proof had alone: an assignment of the
question's variables is a model of what `printQuestion` wrote, in which the printed question has the
question's value. So if the checker accepts a refutation of the question's negation, no assignment makes
the question false. `accepted_proofs_mean_the_rule_holds` puts that with the translation's own theorem.
-/

namespace Link

open Translation (KeyType ValueType Field LogicSlot Assignment BoundEnv Question)
open Classical

attribute [local instance] Translation.keyHasDecidableEq

/-- Each sort's elements, in the model an assignment gives: exact carriers so quantifiers over
`Text`, `Status`, and `RecordId` range over precisely `String`, `String`, and `Nat`. -/
def Elements (s : Checker.Name) : Type :=
  if s = "Text" then String
  else if s = "Status" then String
  else Nat

def defaultElem (s : Checker.Name) : Elements s :=
  if h1 : s = "Text" then by simp [Elements, h1]; exact ""
  else if h2 : s = "Status" then by simp [Elements, h2]; exact ""
  else by simp [Elements, h1, h2]; exact (0 : Nat)

/-- A scalar key value, as a `Checker.Key`. -/
def keyOf : (k : KeyType) → k.Value → Checker.Key Elements
  | .bool, b => .bool b
  | .int, n => .int n
  | .text, s => .elem "Text" s
  | .status, s => .elem "Status" s
  | .recordId, n => .elem "RecordId" n

/-- Recover a scalar key value from a `Checker.Key`, if it has that key sort. -/
def unkeyOf : (k : KeyType) → Checker.Key Elements → Option k.Value
  | .bool, .bool b => some b
  | .int, .int n => some n
  | .text, .elem s x => if h : s = "Text" then some (by subst h; exact x) else none
  | .status, .elem s x => if h : s = "Status" then some (by subst h; exact x) else none
  | .recordId, .elem s x => if h : s = "RecordId" then some (by subst h; exact x) else none
  | _, _ => none

@[simp] theorem unkeyOf_keyOf (k : KeyType) (x : k.Value) :
    unkeyOf k (keyOf k x) = some x := by
  cases k <;> simp [unkeyOf, keyOf]

/-- A scalar key value, as a `Checker.Value`. -/
def keyValueOf : (k : KeyType) → k.Value → Checker.Value Elements
  | .bool, b => .bool b
  | .int, n => .int n
  | .text, s => .elem "Text" s
  | .status, s => .elem "Status" s
  | .recordId, n => .elem "RecordId" n

@[simp] theorem keyValueOf_asKey (k : KeyType) (x : k.Value) :
    (keyValueOf k x).asKey = keyOf k x := by
  cases k <;> rfl

theorem keyValueOf_inj {k : KeyType} {a b : k.Value} :
    keyValueOf k a = keyValueOf k b ↔ a = b := by
  cases k <;> simp [keyValueOf] <;> constructor <;> intro h <;> (try cases h) <;> rfl

/-- A value of a value type, as a value of its sort. -/
def valueOf : (t : ValueType) → t.Value → Checker.Value Elements
  | .bool, value => .bool value
  | .int, value => .int value
  | .text, value => .elem "Text" value
  | .status, value => .elem "Status" value
  | .recordId, value => .elem "RecordId" value
  | .set k, xs => .map fun key =>
      match unkeyOf k key with
      | some x =>
        letI := Translation.keyHasDecidableEq k
        .bool (xs.contains x)
      | none => .unread
  | .map k v, entries => .map fun key =>
      match unkeyOf k key with
      | some x =>
        letI := Translation.keyHasDecidableEq k
        keyValueOf v ((entries.lookup x).getD (Translation.blankKeyValue v))
      | none => .unread

@[simp] theorem valueOf_key_toValue (k : KeyType) (x : k.Value) :
    valueOf k.toValueType (KeyType.toValue x) = keyValueOf k x := by
  cases k <;> rfl

theorem valueOf_key_ofValue (k : KeyType) (x : k.toValueType.Value) :
    keyValueOf k (KeyType.ofValue x) = valueOf k.toValueType x := by
  cases k <;> rfl

theorem valueOf_asKey (k : KeyType) (x : k.toValueType.Value) :
    (valueOf k.toValueType x).asKey = keyOf k (KeyType.ofValue x) := by
  cases k <;> rfl

/-- What a leaf holds, under an assignment. -/
def Leaf.value (values : Assignment) : Leaf → Checker.Value Elements
  | .var slot field => valueOf field.type (values slot field)
  | .text value => .elem "Text" value
  | .status value => .elem "Status" value
  | .recordId value => .elem "RecordId" value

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

theorem keyHasSort_iff_unkeyOf (ls : List Leaf) (k : KeyType) (key : Checker.Key Elements) :
    Checker.KeyHasSort (signatureOf ls) key (sortOfKey k) ↔ (unkeyOf k key).isSome = true := by
  constructor
  · intro h
    cases k <;> cases h <;> rfl
  · intro h
    cases k <;> cases key <;> simp [unkeyOf] at h
    · exact .bool _
    · exact .int _
    · rename_i s x
      subst h; exact .elem "Text" x (by simp [signatureOf])
    · rename_i s x
      subst h; exact .elem "Status" x (by simp [signatureOf])
    · rename_i s x
      subst h; exact .elem "RecordId" x (by simp [signatureOf])

theorem keyValueOf_sorted (ls : List Leaf) {A : Checker.Arrays Elements} (k : KeyType) (x : k.Value) :
    Checker.HasSort (signatureOf ls) A (keyValueOf k x) (sortOfKey k) := by
  cases k
  · exact .bool _
  · exact .int _
  · exact .elem _ _ (by simp [signatureOf])
  · exact .elem _ _ (by simp [signatureOf])
  · exact .elem _ _ (by simp [signatureOf])

theorem hasSort_key_iff (ls : List Leaf) {A : Checker.Arrays Elements} (k : KeyType)
    (v : Checker.Value Elements) :
    Checker.HasSort (signatureOf ls) A v (sortOfKey k) ↔ ∃ x : k.Value, v = keyValueOf k x := by
  constructor
  · intro h
    cases k <;> cases h
    · exact ⟨_, rfl⟩
    · exact ⟨_, rfl⟩
    · exact ⟨_, rfl⟩
    · exact ⟨_, rfl⟩
    · exact ⟨_, rfl⟩
  · rintro ⟨x, rfl⟩
    exact keyValueOf_sorted ls k x

/-- The sort of what a leaf holds. -/
theorem Leaf.value_sorted (ls : List Leaf) (values : Assignment) (l : Leaf) :
    Checker.HasSort (signatureOf ls) (fun _ _ _ => True) (l.value values) l.sort := by
  have hv (t : ValueType) (v : t.Value) :
      Checker.HasSort (signatureOf ls) (fun _ _ _ => True) (valueOf t v) (sortOfType t) := by
    cases t with
    | bool => exact .bool _
    | int => exact .int _
    | text => exact .elem _ _ (by simp [signatureOf])
    | status => exact .elem _ _ (by simp [signatureOf])
    | recordId => exact .elem _ _ (by simp [signatureOf])
    | set k =>
      refine .map trivial (fun key hk => ?_) (fun key hnk => ?_)
      · have hsome := (keyHasSort_iff_unkeyOf ls k key).1 hk
        cases hu : unkeyOf k key with
        | none => simp [hu] at hsome
        | some x => exact .bool _
      · cases hu : unkeyOf k key with
        | none => rfl
        | some x =>
          exfalso
          exact hnk ((keyHasSort_iff_unkeyOf ls k key).2 (by simp [hu]))
    | map k val =>
      refine .map trivial (fun key hk => ?_) (fun key hnk => ?_)
      · have hsome := (keyHasSort_iff_unkeyOf ls k key).1 hk
        cases hu : unkeyOf k key with
        | none => simp [hu] at hsome
        | some x => exact keyValueOf_sorted ls val _
      · cases hu : unkeyOf k key with
        | none => rfl
        | some x =>
          exfalso
          exact hnk ((keyHasSort_iff_unkeyOf ls k key).2 (by simp [hu]))
  cases l with
  | var slot field => exact hv _ _
  | text _ => exact .elem _ _ (by simp [signatureOf])
  | status _ => exact .elem _ _ (by simp [signatureOf])
  | recordId _ => exact .elem _ _ (by simp [signatureOf])

/-- The model an assignment gives. -/
noncomputable def modelOf (ls : List Leaf) (values : Assignment) : Checker.Model (signatureOf ls) :=
  Checker.noDataModel (signatureOf ls) rfl Elements defaultElem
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

variable {ls : List Leaf} {values : Assignment}

/-- A `Checker.Term` only mentions free variables from `allowed`. -/
def AllowedVars (allowed : List Checker.Var) (t : Checker.Term) : Prop :=
  ∀ w ∈ Checker.Term.freeVars t, w ∈ allowed

/-- Every variable in `allowed` is a quantifier variable `q.{d}` with `d < depth`. -/
def BelowDepth (depth : Nat) (allowed : List Checker.Var) : Prop :=
  ∀ w ∈ allowed, ∃ d, d < depth ∧ w.name = s!"q.{d}"

theorem belowDepth_mono {d1 d2 : Nat} {allowed : List Checker.Var}
    (hle : d1 ≤ d2) (hb : BelowDepth d1 allowed) : BelowDepth d2 allowed :=
  fun w hw => let ⟨d, hlt, hname⟩ := hb w hw; ⟨d, Nat.lt_of_lt_of_le hlt hle, hname⟩

theorem belowDepth_cons {depth : Nat} {allowed : List Checker.Var} {ty : Checker.Ty}
    (hb : BelowDepth depth allowed) :
    BelowDepth (depth + 1) (⟨s!"q.{depth}", ty⟩ :: allowed) := by
  intro w hw
  rcases List.mem_cons.1 hw with rfl | hrest
  · exact ⟨depth, Nat.lt_succ_self depth, rfl⟩
  · exact belowDepth_mono (Nat.le_succ depth) hb w hrest

private theorem digitChar_inj {a b : Nat} (ha : a < 10) (hb : b < 10)
    (h : Nat.digitChar a = Nat.digitChar b) : a = b := by
  have hall : ∀ x : Fin 10, ∀ y : Fin 10, Nat.digitChar x.val = Nat.digitChar y.val → x.val = y.val := by
    decide
  exact hall ⟨a, ha⟩ ⟨b, hb⟩ h

private theorem toDigitsCore_acc : ∀ fuel n ds,
    Nat.toDigitsCore 10 fuel n ds = Nat.toDigitsCore 10 fuel n [] ++ ds
  | 0, _, _ => rfl
  | fuel + 1, n, ds => by
    simp only [Nat.toDigitsCore]
    split
    · rfl
    · rw [toDigitsCore_acc fuel _ (Nat.digitChar (n % 10) :: ds),
          toDigitsCore_acc fuel _ [Nat.digitChar (n % 10)]]
      simp [List.append_assoc]

private theorem toDigitsCore_inj : ∀ fuel {a b : Nat}, a < fuel → b < fuel →
    Nat.toDigitsCore 10 fuel a [] = Nat.toDigitsCore 10 fuel b [] → a = b
  | 0, _, _, ha, _, _ => absurd ha (Nat.not_lt_zero _)
  | fuel + 1, a, b, ha, hb, h => by
    simp only [Nat.toDigitsCore] at h
    split at h <;> split at h
    · rename_i ha0 hb0
      have hc : Nat.digitChar (a % 10) = Nat.digitChar (b % 10) := by simpa using h
      have hm := digitChar_inj (Nat.mod_lt a (by omega)) (Nat.mod_lt b (by omega)) hc
      omega
    · rename_i ha0 hb0
      rw [toDigitsCore_acc] at h
      have hlen := congrArg List.length h
      have hne : Nat.toDigitsCore 10 fuel (b / 10) [] ≠ [] := by
        cases fuel with
        | zero => omega
        | succ f =>
          simp only [Nat.toDigitsCore]
          split
          · simp
          · rw [toDigitsCore_acc]; simp
      cases hc : Nat.toDigitsCore 10 fuel (b / 10) [] with
      | nil => exact absurd hc hne
      | cons _ _ => simp [hc] at hlen
    · rename_i ha0 hb0
      rw [toDigitsCore_acc] at h
      have hlen := congrArg List.length h
      have hne : Nat.toDigitsCore 10 fuel (a / 10) [] ≠ [] := by
        cases fuel with
        | zero => omega
        | succ f =>
          simp only [Nat.toDigitsCore]
          split
          · simp
          · rw [toDigitsCore_acc]; simp
      cases hc : Nat.toDigitsCore 10 fuel (a / 10) [] with
      | nil => exact absurd hc hne
      | cons _ _ => simp [hc] at hlen
    · rename_i ha0 hb0
      rw [toDigitsCore_acc fuel (a / 10), toDigitsCore_acc fuel (b / 10)] at h
      have hdiv := List.append_inj_left' h rfl
      have hmod := List.append_inj_right' h rfl
      have hc : Nat.digitChar (a % 10) = Nat.digitChar (b % 10) := by simpa using hmod
      have hm := digitChar_inj (Nat.mod_lt a (by omega)) (Nat.mod_lt b (by omega)) hc
      have hd := toDigitsCore_inj fuel (by omega) (by omega) hdiv
      omega

private theorem nat_repr_inj {a b : Nat} (h : Nat.repr a = Nat.repr b) : a = b := by
  have hd : Nat.toDigits 10 a = Nat.toDigits 10 b := String.ofList_injective h
  have hfuel : ∀ f1 f2 n, n < f1 → n < f2 →
      Nat.toDigitsCore 10 f1 n [] = Nat.toDigitsCore 10 f2 n [] := by
    intro f1; induction f1 with
    | zero => intro _ _ h1; omega
    | succ f1 ih =>
      intro f2 n h1 h2
      cases f2 with
      | zero => omega
      | succ f2 =>
        simp only [Nat.toDigitsCore]
        split
        · rfl
        · rw [toDigitsCore_acc f1, toDigitsCore_acc f2, ih f2 (n / 10) (by omega) (by omega)]
  let hm := max a b + 1
  have h1 := hfuel (a + 1) hm a (by omega) (by omega)
  have h2 := hfuel (b + 1) hm b (by omega) (by omega)
  simp only [Nat.toDigits] at hd
  exact toDigitsCore_inj hm (by omega) (by omega) (h1.symm.trans (hd.trans h2))

theorem var_not_in_belowDepth {depth : Nat} {allowed : List Checker.Var} {ty : Checker.Ty}
    (hb : BelowDepth depth allowed) : ⟨s!"q.{depth}", ty⟩ ∉ allowed := by
  intro hmem
  obtain ⟨d, hlt, hname⟩ := hb _ hmem
  have hd_eq : depth = d := by
    have h1 : "q." ++ toString depth = "q." ++ toString d := hname
    have h2 : Nat.repr depth = Nat.repr d := by simpa using h1
    exact nat_repr_inj h2
  omega

theorem allowedVars_subset {a b : List Checker.Var} {t : Checker.Term}
    (hsub : ∀ w ∈ a, w ∈ b) (ha : AllowedVars a t) : AllowedVars b t :=
  fun w hw => hsub w (ha w hw)

theorem allowedVars_app {allowed : List Checker.Var} {h : Checker.Head} {args : List Checker.Term}
    (hargs : ∀ a ∈ args, AllowedVars allowed a) : AllowedVars allowed (.app h args) := by
  intro w hw
  have go : ∀ ts : List Checker.Term, (∀ a ∈ ts, AllowedVars allowed a) →
      w ∈ Checker.Term.freeVarsList ts → w ∈ allowed := by
    intro ts hts hmem
    induction ts with
    | nil => simp [Checker.Term.freeVarsList] at hmem
    | cons a as ih =>
      simp only [Checker.Term.freeVarsList, List.mem_append] at hmem
      rcases hmem with ha | has
      · exact hts a (by simp) w ha
      · exact ih (fun b hb => hts b (by simp [hb])) has
  exact go args hargs hw

theorem allowedVars_quant_one {allowed : List Checker.Var} {q : Checker.Quantifier}
    {v : Checker.Var} {body : Checker.Term} (hbody : AllowedVars (v :: allowed) body) :
    AllowedVars allowed (.quant q [v] body) := by
  intro w hw
  simp only [Checker.Term.freeVars, List.mem_filter, List.contains_cons, List.contains_nil,
    Bool.or_false, Bool.not_eq_true', beq_eq_false_iff_ne, ne_eq] at hw
  rcases List.mem_cons.1 (hbody w hw.1) with rfl | hrest
  · exact absurd rfl hw.2
  · exact hrest

theorem eval_leaf {env : Checker.Env (modelOf ls values)}
    (hgood : namesAreGood ls = true) {l : Leaf} (hl : l ∈ ls) :
    Checker.eval (modelOf ls values) (.app (.symbol l.name) []) env = l.value values := by
  simp only [namesAreGood, List.all_eq_true, beq_iff_eq] at hgood
  rw [Checker.eval_symbol]
  show (match firstNamed l.name ls with
    | some l => l.value values
    | none => .bool false) = l.value values
  rw [hgood l hl]

theorem eval_literalKey {env : Checker.Env (modelOf ls values)}
    (hgood : namesAreGood ls = true) (k : KeyType) (v : k.Value)
    (hl : ∀ l ∈ literalKeyLeaves k v, l ∈ ls) :
    Checker.eval (modelOf ls values) (literalKeyTerm k v) env = keyValueOf k v := by
  cases k
  · simp only [literalKeyTerm, Checker.eval_bool]; rfl
  · simp only [literalKeyTerm, Checker.eval_int]; rfl
  · exact eval_leaf (l := .text v) hgood (hl (.text v) (by simp [literalKeyLeaves]))
  · exact eval_leaf (l := .status v) hgood (hl (.status v) (by simp [literalKeyLeaves]))
  · exact eval_leaf (l := .recordId v) hgood (hl (.recordId v) (by simp [literalKeyLeaves]))

theorem allowedVars_literalKey (allowed : List Checker.Var) (k : KeyType) (v : k.Value) :
    AllowedVars allowed (literalKeyTerm k v) := by
  cases k <;> intro w hw <;> simp [literalKeyTerm, Checker.Term.freeVars, Checker.Term.freeVarsList] at hw

/-- Whether a `ValueType` is scalar (not a set or map). -/
def isScalarType : ValueType → Bool
  | .set _ | .map _ _ => false
  | _ => true

theorem scalar_valueOf_inj {t : ValueType} (hs : isScalarType t = true) {a b : t.Value} :
    valueOf t a = valueOf t b ↔ a = b := by
  cases t <;> simp [isScalarType, valueOf] at hs ⊢ <;> constructor <;> intro h <;> (try cases h) <;> rfl

theorem scalar_equiv_iff {t : ValueType} (hs : isScalarType t = true) (a b : t.Value) :
    ValueType.equiv t a b = true ↔ a = b := by
  cases t <;> simp [isScalarType, ValueType.equiv] at hs ⊢

theorem set_equiv_iff {k : KeyType} (a b : List k.Value) :
    ValueType.equiv (.set k) a b = true ↔
      ∀ x : k.Value, a.contains x = b.contains x := by
  simp only [ValueType.equiv, Bool.and_eq_true, List.all_eq_true]
  constructor
  · rintro ⟨hab, hba⟩ x
    by_cases hax : a.contains x = true
    · have hbx : b.contains x = true := hab x (List.contains_iff_mem.1 hax)
      rw [hax, hbx]
    · by_cases hbx : b.contains x = true
      · exact absurd (hba x (List.contains_iff_mem.1 hbx)) hax
      · cases ha : a.contains x <;> cases hb : b.contains x <;> simp_all
  · intro heq
    refine ⟨fun x hx => ?_, fun x hx => ?_⟩
    · rw [← heq x]; exact List.contains_iff_mem.2 hx
    · rw [heq x]; exact List.contains_iff_mem.2 hx

theorem map_lookup_none_of_not_mem {k v : KeyType} (m : List (k.Value × v.Value)) (x : k.Value)
    (h : ∀ p ∈ m, p.1 ≠ x) :
    m.lookup x = none := by
  induction m with
  | nil => rfl
  | cons p ps ih =>
    simp only [List.lookup]
    have hne : p.1 ≠ x := h p (by simp)
    have hbeq : (x == p.1) = false := beq_false_of_ne (Ne.symm hne)
    rw [hbeq]
    exact ih fun q hq => h q (by simp [hq])

theorem map_equiv_iff {k v : KeyType} (a b : List (k.Value × v.Value)) :
    ValueType.equiv (.map k v) a b = true ↔
      ∀ x : k.Value,
        (a.lookup x).getD (Translation.blankKeyValue v) =
        (b.lookup x).getD (Translation.blankKeyValue v) := by
  simp only [ValueType.equiv, Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq]
  constructor
  · rintro ⟨hab, hba⟩ x
    by_cases ha : ∃ p ∈ a, p.1 = x
    · obtain ⟨p, hp, rfl⟩ := ha; exact hab p hp
    · by_cases hb : ∃ p ∈ b, p.1 = x
      · obtain ⟨p, hp, rfl⟩ := hb; exact hba p hp
      · rw [map_lookup_none_of_not_mem a x (fun p hp heq => ha ⟨p, hp, heq⟩),
            map_lookup_none_of_not_mem b x (fun p hp heq => hb ⟨p, hp, heq⟩)]
  · intro heq
    exact ⟨fun p _ => heq p.1, fun p _ => heq p.1⟩

/-- The bound-variable map matches `benv` under `env`, and every entry only uses variables in `allowed`. -/
structure BindMapOk (ls : List Leaf) (values : Assignment) (benv : BoundEnv)
    (env : Checker.Env (modelOf ls values)) (allowed : List Checker.Var)
    (bound : List (String × KeyType)) (bmap : BindMap) : Prop where
  allowed_ok : ∀ n k ct, lookupBind bmap n k = some ct → AllowedVars allowed ct
  eval_ok : ∀ n k ct, lookupBind bmap n k = some ct →
    Checker.eval (modelOf ls values) ct env = keyValueOf k (benv n k)
  unbound_ok : ∀ n k, lookupBind bmap n k = none → benv n k = Translation.blankKeyValue k
  bound_match : ∀ n k, (lookupBind bmap n k).isSome = bound.any (fun p => p.1 == n && p.2 == k)

theorem bindMapOk_empty (env : Checker.Env (modelOf ls values)) (allowed : List Checker.Var) :
    BindMapOk ls values BoundEnv.empty env allowed [] [] where
  allowed_ok := fun _ _ _ h => by simp [lookupBind] at h
  eval_ok := fun _ _ _ h => by simp [lookupBind] at h
  unbound_ok := fun _ _ _ => rfl
  bound_match := fun _ _ => rfl

theorem bindMapOk_cons {benv : BoundEnv} {env : Checker.Env (modelOf ls values)}
    {allowed : List Checker.Var} {bound : List (String × KeyType)} {bmap : BindMap}
    (hok : BindMapOk ls values benv env allowed bound bmap)
    (name : String) (k : KeyType) (x : k.Value) (cx : Checker.Term)
    (hallow : AllowedVars allowed cx)
    (heval : Checker.eval (modelOf ls values) cx env = keyValueOf k x) :
    BindMapOk ls values (benv.set name k x) env allowed ((name, k) :: bound) ((name, k, cx) :: bmap) where
  allowed_ok := fun n k' ct h => by
    simp only [lookupBind] at h
    split at h
    · simp only [Option.some.injEq] at h; subst h; exact hallow
    · exact hok.allowed_ok n k' ct h
  eval_ok := fun n k' ct h => by
    simp only [lookupBind] at h
    split at h
    · rename_i heq
      obtain ⟨rfl, rfl⟩ := heq
      simp only [Option.some.injEq] at h; subst h
      simp [BoundEnv.set]; exact heval
    · rename_i hne
      have hset : (benv.set name k x) n k' = benv n k' := by
        unfold BoundEnv.set
        by_cases hn : n = name
        · subst hn
          have hk' : k' ≠ k := fun hkk => hne ⟨rfl, hkk.symm⟩
          simp [hk']
        · simp [hn]
      rw [hset]
      exact hok.eval_ok n k' ct h
  unbound_ok := fun n k' h => by
    simp only [lookupBind] at h
    split at h
    · simp at h
    · rename_i hne
      have hset : (benv.set name k x) n k' = benv n k' := by
        unfold BoundEnv.set
        by_cases hn : n = name
        · subst hn
          have hk' : k' ≠ k := fun hkk => hne ⟨rfl, hkk.symm⟩
          simp [hk']
        · simp [hn]
      rw [hset]
      exact hok.unbound_ok n k' h
  bound_match := fun n k' => by
    simp only [lookupBind, List.any_cons]
    by_cases heq : name = n ∧ k = k'
    · obtain ⟨rfl, rfl⟩ := heq; simp
    · simp only [heq, ↓reduceIte]
      have hbf : (name == n && k == k') = false := by
        by_cases hn : name = n
        · subst hn
          have hk' : k ≠ k' := fun hkk => heq ⟨rfl, hkk⟩
          simp [beq_false_of_ne hk']
        · simp [beq_false_of_ne hn]
      rw [hbf, Bool.false_or]
      exact hok.bound_match n k'

theorem bindMapOk_lift_env {benv : BoundEnv} {env : Checker.Env (modelOf ls values)}
    {depth : Nat} {allowed : List Checker.Var} {bound : List (String × KeyType)} {bmap : BindMap}
    (hb : BelowDepth depth allowed)
    (hok : BindMapOk ls values benv env allowed bound bmap)
    (ty : Checker.Ty) (a : Checker.Value Elements) :
    BindMapOk ls values benv (env.set ⟨s!"q.{depth}", ty⟩ a)
      (⟨s!"q.{depth}", ty⟩ :: allowed) bound bmap where
  allowed_ok := fun n k ct h =>
    allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hok.allowed_ok n k ct h)
  eval_ok := fun n k ct h => by
    have hnotfree : Checker.Term.hasFree ⟨s!"q.{depth}", ty⟩ ct = false := by
      unfold Checker.Term.hasFree
      cases hc : (Checker.Term.freeVars ct).contains ⟨s!"q.{depth}", ty⟩ with
      | false => rfl
      | true =>
        exact absurd (hok.allowed_ok n k ct h _ (List.contains_iff_mem.1 hc)) (var_not_in_belowDepth hb)
    rw [Checker.eval_set_not_free ⟨s!"q.{depth}", ty⟩ a ct env hnotfree]
    exact hok.eval_ok n k ct h
  unbound_ok := hok.unbound_ok
  bound_match := hok.bound_match

theorem allowedVars_printWith_setMem_mapSelect :
    (∀ (t : ValueType) (q : Translation.Term t) (depth : Nat) (allowed : List Checker.Var) (bmap : BindMap),
      (∀ n k ct, lookupBind bmap n k = some ct → AllowedVars allowed ct) →
      AllowedVars allowed (printWith depth bmap q)) ∧
    (∀ (k : KeyType) (s : Translation.Term (.set k)) (cx : Checker.Term)
        (depth : Nat) (allowed : List Checker.Var) (bmap : BindMap),
      (∀ n k' ct, lookupBind bmap n k' = some ct → AllowedVars allowed ct) →
      AllowedVars allowed cx →
      AllowedVars allowed (printSetMem depth bmap s cx)) ∧
    (∀ (k v : KeyType) (m : Translation.Term (.map k v)) (cx : Checker.Term)
        (depth : Nat) (allowed : List Checker.Var) (bmap : BindMap),
      (∀ n k' ct, lookupBind bmap n k' = some ct → AllowedVars allowed ct) →
      AllowedVars allowed cx →
      AllowedVars allowed (printMapSelect depth bmap m cx)) := by
  have go : ∀ {t : ValueType} (q : Translation.Term t),
      (∀ depth allowed bmap,
        (∀ n k ct, lookupBind bmap n k = some ct → AllowedVars allowed ct) →
        AllowedVars allowed (printWith depth bmap q)) ∧
      (∀ (k : KeyType) (heq : t = .set k) cx depth allowed bmap,
        (∀ n k' ct, lookupBind bmap n k' = some ct → AllowedVars allowed ct) →
        AllowedVars allowed cx →
        AllowedVars allowed (printSetMemAux depth bmap q k heq cx)) ∧
      (∀ (k v : KeyType) (heq : t = .map k v) cx depth allowed bmap,
        (∀ n k' ct, lookupBind bmap n k' = some ct → AllowedVars allowed ct) →
        AllowedVars allowed cx →
        AllowedVars allowed (printMapSelectAux depth bmap q k v heq cx)) := by
    intro t q
    induction q with
    | var slot field =>
      refine ⟨fun _ _ _ _ => allowedVars_app (by simp), ?_, ?_⟩
      · intro k heq cx _ _ _ _ hcx
        exact allowedVars_app (by intro a ha; simp at ha; rcases ha with rfl | rfl; exact allowedVars_app (by simp); exact hcx)
      · intro k v heq cx _ _ _ _ hcx
        exact allowedVars_app (by intro a ha; simp at ha; rcases ha with rfl | rfl; exact allowedVars_app (by simp); exact hcx)
    | const val =>
      rename_i t
      refine ⟨fun _ allowed _ _ => ?_, ?_, ?_⟩
      · cases t <;> intro w hw <;> simp [printWith, literalTerm, Checker.Term.freeVars, Checker.Term.freeVarsList] at hw
      · intro k heq cx _ allowed _ _ hcx
        cases heq
        change AllowedVars allowed (val.foldr
          (fun e acc => .or [.eq cx (literalKeyTerm k e), acc]) (.bool false))
        induction val with
        | nil => intro w hw; simp [Checker.Term.freeVars] at hw
        | cons e es ih =>
          apply allowedVars_app
          intro a ha; simp at ha; rcases ha with rfl | rfl
          · apply allowedVars_app
            intro b hb; simp at hb; rcases hb with rfl | rfl
            · exact hcx
            · exact allowedVars_literalKey allowed k e
          · exact ih
      · intro k v heq cx _ allowed _ _ hcx
        cases heq
        change AllowedVars allowed (val.foldr
          (fun p acc => .ite (.eq cx (literalKeyTerm k p.1)) (literalKeyTerm v p.2) acc)
          (literalKeyTerm v (Translation.blankKeyValue v)))
        induction val with
        | nil => exact allowedVars_literalKey allowed v _
        | cons p ps ih =>
          apply allowedVars_app
          intro a ha; simp at ha; rcases ha with rfl | rfl | rfl
          · apply allowedVars_app
            intro b hb; simp at hb; rcases hb with rfl | rfl
            · exact hcx
            · exact allowedVars_literalKey allowed k p.1
          · exact allowedVars_literalKey allowed v p.2
          · exact ih
    | eq a b iha ihb =>
      rename_i t
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
      cases t with
      | set k =>
        apply allowedVars_quant_one
        apply allowedVars_app
        intro x hx; simp at hx; rcases hx with rfl | rfl
        · exact iha.2.1 k rfl _ (depth + 1) _ bmap
            (fun n k' ct h => allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h))
            (fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self)
        · exact ihb.2.1 k rfl _ (depth + 1) _ bmap
            (fun n k' ct h => allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h))
            (fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self)
      | map k v =>
        apply allowedVars_quant_one
        apply allowedVars_app
        intro x hx; simp at hx; rcases hx with rfl | rfl
        · exact iha.2.2 k v rfl _ (depth + 1) _ bmap
            (fun n k' ct h => allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h))
            (fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self)
        · exact ihb.2.2 k v rfl _ (depth + 1) _ bmap
            (fun n k' ct h => allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h))
            (fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self)
      | bool | int | text | status | recordId =>
        apply allowedVars_app
        intro x hx; simp at hx; rcases hx with rfl | rfl
        · exact iha.1 depth allowed bmap hbm
        · exact ihb.1 depth allowed bmap hbm
    | lt a b iha ihb | add a b iha ihb | sub a b iha ihb | conj a b iha ihb
    | disj a b iha ihb | implies a b iha ihb | mul a b iha ihb =>
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
      apply allowedVars_app
      intro x hx; simp at hx; rcases hx with rfl | rfl
      · exact iha.1 depth allowed bmap hbm
      · exact ihb.1 depth allowed bmap hbm
    | neg a iha =>
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
      apply allowedVars_app
      intro x hx; simp at hx; subst hx; exact iha.1 depth allowed bmap hbm
    | ite c a b ihc iha ihb =>
      refine ⟨fun depth allowed bmap hbm => ?_, ?_, ?_⟩
      · apply allowedVars_app
        intro x hx; simp at hx; rcases hx with rfl | rfl | rfl
        · exact ihc.1 depth allowed bmap hbm
        · exact iha.1 depth allowed bmap hbm
        · exact ihb.1 depth allowed bmap hbm
      · intro k heq cx depth allowed bmap hbm hcx
        cases heq
        apply allowedVars_app
        intro x hx; simp at hx; rcases hx with rfl | rfl | rfl
        · exact ihc.1 depth allowed bmap hbm
        · exact iha.2.1 k rfl cx depth allowed bmap hbm hcx
        · exact ihb.2.1 k rfl cx depth allowed bmap hbm hcx
      · intro k v heq cx depth allowed bmap hbm hcx
        cases heq
        apply allowedVars_app
        intro x hx; simp at hx; rcases hx with rfl | rfl | rfl
        · exact ihc.1 depth allowed bmap hbm
        · exact iha.2.2 k v rfl cx depth allowed bmap hbm hcx
        · exact ihb.2.2 k v rfl cx depth allowed bmap hbm hcx
    | bvar name k =>
      refine ⟨fun _ allowed bmap hbm => ?_, (fun _ h => by cases k <;> cases h), (fun _ _ h => by cases k <;> cases h)⟩
      simp only [printWith]
      cases hl : lookupBind bmap name k with
      | some ct => exact hbm name k ct hl
      | none => exact allowedVars_literalKey allowed k _
    | setEmpty k =>
      refine ⟨fun _ _ _ _ w hw => by simp [printWith, Checker.Term.freeVars] at hw, ?_, (fun _ _ h => by cases h)⟩
      intro _ heq _ _ _ _ _ _ w hw; cases heq; simp [printSetMemAux, Checker.Term.freeVars] at hw
    | setMem s x ihs ihx =>
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
      exact ihs.2.1 _ rfl _ depth allowed bmap hbm (ihx.1 depth allowed bmap hbm)
    | setAdd s y ihs ihy =>
      rename_i k
      refine ⟨fun _ _ _ _ w hw => by simp [printWith, Checker.Term.freeVars] at hw, ?_, (fun _ _ h => by cases h)⟩
      intro _ heq cx depth allowed bmap hbm hcx
      cases heq
      apply allowedVars_app
      intro a ha; simp at ha; rcases ha with rfl | rfl
      · apply allowedVars_app
        intro b hb; simp at hb; rcases hb with rfl | rfl
        · exact hcx
        · exact ihy.1 depth allowed bmap hbm
      · exact ihs.2.1 k rfl cx depth allowed bmap hbm hcx
    | setDel s y ihs ihy =>
      rename_i k
      refine ⟨fun _ _ _ _ w hw => by simp [printWith, Checker.Term.freeVars] at hw, ?_, (fun _ _ h => by cases h)⟩
      intro _ heq cx depth allowed bmap hbm hcx
      cases heq
      apply allowedVars_app
      intro a ha; simp at ha; rcases ha with rfl | rfl
      · apply allowedVars_app
        intro b hb; simp at hb; subst hb
        apply allowedVars_app
        intro c hc; simp at hc; rcases hc with rfl | rfl
        · exact hcx
        · exact ihy.1 depth allowed bmap hbm
      · exact ihs.2.1 k rfl cx depth allowed bmap hbm hcx
    | setFilt s name pred ihs ihp =>
      rename_i k
      refine ⟨fun _ _ _ _ w hw => by simp [printWith, Checker.Term.freeVars] at hw, ?_, (fun _ _ h => by cases h)⟩
      intro _ heq cx depth allowed bmap hbm hcx
      cases heq
      apply allowedVars_app
      intro a ha; simp at ha; rcases ha with rfl | rfl
      · exact ihs.2.1 k rfl cx depth allowed bmap hbm hcx
      · refine ihp.1 depth allowed ((name, k, cx) :: bmap) fun n k' ct h => ?_
        simp only [lookupBind] at h
        split at h
        · simp only [Option.some.injEq] at h; subst h; exact hcx
        · exact hbm n k' ct h
    | mapEmpty k v =>
      refine ⟨fun _ _ _ _ w hw => by simp [printWith, Checker.Term.freeVars] at hw, (fun _ h => by cases h), ?_⟩
      intro _ _ heq _ _ allowed _ _ _; cases heq; exact allowedVars_literalKey allowed v _
    | mapSelect m x ihm ihx =>
      rename_i k v
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases v <;> cases h), (fun _ _ h => by cases v <;> cases h)⟩
      exact ihm.2.2 _ _ rfl _ depth allowed bmap hbm (ihx.1 depth allowed bmap hbm)
    | mapStore m y val ihm ihy ihv =>
      rename_i k v
      refine ⟨fun _ _ _ _ w hw => by simp [printWith, Checker.Term.freeVars] at hw, (fun _ h => by cases h), ?_⟩
      intro _ _ heq cx depth allowed bmap hbm hcx
      cases heq
      apply allowedVars_app
      intro a ha; simp at ha; rcases ha with rfl | rfl | rfl
      · apply allowedVars_app
        intro b hb; simp at hb; rcases hb with rfl | rfl
        · exact hcx
        · exact ihy.1 depth allowed bmap hbm
      · exact ihv.1 depth allowed bmap hbm
      · exact ihm.2.2 k v rfl cx depth allowed bmap hbm hcx
    | forAll s name body ihs ihb =>
      rename_i k
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
      apply allowedVars_quant_one
      apply allowedVars_app
      intro a ha; simp at ha; rcases ha with rfl | rfl
      · exact ihs.2.1 k rfl _ (depth + 1) _ bmap
          (fun n k' ct h => allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h))
          (fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self)
      · refine ihb.1 (depth + 1) _ ((name, k, .var ⟨s!"q.{depth}", sortOfKey k⟩) :: bmap) fun n k' ct h => ?_
        simp only [lookupBind] at h
        split at h
        · simp only [Option.some.injEq] at h; subst h
          intro w hw; simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
        · exact allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h)
    | exists_ s name body ihs ihb =>
      rename_i k
      refine ⟨fun depth allowed bmap hbm => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
      apply allowedVars_quant_one
      apply allowedVars_app
      intro a ha; simp at ha; rcases ha with rfl | rfl
      · exact ihs.2.1 k rfl _ (depth + 1) _ bmap
          (fun n k' ct h => allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h))
          (fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self)
      · refine ihb.1 (depth + 1) _ ((name, k, .var ⟨s!"q.{depth}", sortOfKey k⟩) :: bmap) fun n k' ct h => ?_
        simp only [lookupBind] at h
        split at h
        · simp only [Option.some.injEq] at h; subst h
          intro w hw; simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
        · exact allowedVars_subset (fun w hw => List.mem_cons_of_mem _ hw) (hbm n k' ct h)
    | closed term iht =>
      refine ⟨fun depth allowed _ _ => iht.1 depth allowed [] (fun _ _ _ h => by simp [lookupBind] at h), ?_, ?_⟩
      · intro k heq cx depth allowed _ _ hcx
        cases heq
        exact iht.2.1 k rfl cx depth allowed [] (fun _ _ _ h => by simp [lookupBind] at h) hcx
      · intro k v heq cx depth allowed _ _ hcx
        cases heq
        exact iht.2.2 k v rfl cx depth allowed [] (fun _ _ _ h => by simp [lookupBind] at h) hcx
  exact ⟨fun _ q => (go q).1, fun k s => (go s).2.1 k rfl, fun k v m => (go m).2.2 k v rfl⟩

theorem eval_printWith_all (hgood : namesAreGood ls = true) :
    ∀ {t : ValueType} (q : Translation.Term t),
      (isScalarType t = true →
        ∀ depth allowed bound bmap benv env,
          BelowDepth depth allowed →
          BindMapOk ls values benv env allowed bound bmap →
          (∀ l ∈ leavesWith bound q, l ∈ ls) →
          Checker.eval (modelOf ls values) (printWith depth bmap q) env =
            valueOf t (q.evalBound values benv)) ∧
      (∀ (k : KeyType) (heq : t = .set k) cx (xv : k.Value) depth allowed bound bmap benv env,
        BelowDepth depth allowed →
        BindMapOk ls values benv env allowed bound bmap →
        AllowedVars allowed cx →
        Checker.eval (modelOf ls values) cx env = keyValueOf k xv →
        (∀ l ∈ leavesWith bound q, l ∈ ls) →
        Checker.eval (modelOf ls values) (printSetMemAux depth bmap q k heq cx) env =
          .bool ((heq ▸ q.evalBound values benv : ValueType.Value (.set k)).contains xv)) ∧
      (∀ (k v : KeyType) (heq : t = .map k v) cx (xv : k.Value) depth allowed bound bmap benv env,
        BelowDepth depth allowed →
        BindMapOk ls values benv env allowed bound bmap →
        AllowedVars allowed cx →
        Checker.eval (modelOf ls values) cx env = keyValueOf k xv →
        (∀ l ∈ leavesWith bound q, l ∈ ls) →
        Checker.eval (modelOf ls values) (printMapSelectAux depth bmap q k v heq cx) env =
          keyValueOf v (((heq ▸ q.evalBound values benv : ValueType.Value (.map k v)).lookup xv).getD (Translation.blankKeyValue v))) := by
  intro t q
  induction q with
  | var slot field =>
    refine ⟨fun _ _ _ _ _ _ _ _ _ hl => eval_leaf (l := .var slot field) hgood (hl _ (by simp [leavesWith])), ?_, ?_⟩
    · intro k heq cx xv _ _ _ _ _ env _ _ _ hcx hl
      cases field with
      | mk fname fty =>
        cases heq
        simp only [printSetMemAux, Checker.eval_select,
          eval_leaf (l := .var slot ⟨fname, .set k⟩) hgood (hl _ (by simp [leavesWith])),
          hcx, Leaf.value, valueOf, Checker.Value.read, Translation.Term.evalBound]
        dsimp only [modelOf, Checker.noDataModel]
        rw [keyValueOf_asKey, unkeyOf_keyOf]
    · intro k v heq cx xv _ _ _ _ _ env _ _ _ hcx hl
      cases field with
      | mk fname fty =>
        cases heq
        simp only [printMapSelectAux, Checker.eval_select,
          eval_leaf (l := .var slot ⟨fname, .map k v⟩) hgood (hl _ (by simp [leavesWith])),
          hcx, Leaf.value, valueOf, Checker.Value.read, Translation.Term.evalBound]
        dsimp only [modelOf, Checker.noDataModel]
        rw [keyValueOf_asKey, unkeyOf_keyOf]
  | const val =>
    rename_i t
    refine ⟨fun hs _ _ _ _ _ _ _ _ hl => ?_, ?_, ?_⟩
    · cases t <;> simp [isScalarType] at hs
      · simp [printWith, literalTerm, Checker.eval_bool, Translation.Term.evalBound, valueOf]; rfl
      · simp [printWith, literalTerm, Checker.eval_int, Translation.Term.evalBound, valueOf]; rfl
      · exact eval_leaf (l := .text val) hgood (hl _ (by simp [leavesWith, literalLeaves]))
      · exact eval_leaf (l := .status val) hgood (hl _ (by simp [leavesWith, literalLeaves]))
      · exact eval_leaf (l := .recordId val) hgood (hl _ (by simp [leavesWith, literalLeaves]))
    · intro k heq cx xv _ _ _ _ _ env _ _ _ hcx hl
      cases heq
      change Checker.eval (modelOf ls values)
        (val.foldr (fun e acc => .or [.eq cx (literalKeyTerm k e), acc]) (.bool false)) env =
        .bool (val.contains xv)
      induction val with
      | nil => simp [Checker.eval_bool]
      | cons e es ih =>
        simp only [leavesWith, literalLeaves, List.flatMap_cons, List.mem_append, or_imp, forall_and] at hl
        simp only [List.foldr_cons, Checker.eval_or, List.map_cons, List.map_nil, Checker.eval_eq, hcx,
          eval_literalKey hgood k e hl.1, ih (by simpa [leavesWith, literalLeaves] using hl.2),
          Checker.Value.ofBool, Checker.Value.asBool, List.contains_cons]
        show Checker.Value.bool _ = Checker.Value.bool _
        congr 1
        dsimp only [modelOf, Checker.noDataModel]
        by_cases h : xv = e
        · subst h; simp
        · have hkv : keyValueOf k xv ≠ keyValueOf k e := fun heq => h (keyValueOf_inj.1 heq)
          simp [hkv, h]
    · intro k v heq cx xv _ _ _ _ _ env _ _ _ hcx hl
      cases heq
      change Checker.eval (modelOf ls values)
        (val.foldr (fun p acc => .ite (.eq cx (literalKeyTerm k p.1)) (literalKeyTerm v p.2) acc)
          (literalKeyTerm v (Translation.blankKeyValue v))) env =
        keyValueOf v ((val.lookup xv).getD (Translation.blankKeyValue v))
      simp only [leavesWith, literalLeaves, List.mem_append, or_imp, forall_and] at hl
      obtain ⟨hl_entries, hl_blank⟩ := hl
      induction val with
      | nil =>
        simp only [List.foldr_nil, List.lookup, Option.getD_none]
        exact eval_literalKey hgood v _ hl_blank
      | cons p ps ih =>
        simp only [List.flatMap_cons, List.mem_append, or_imp, forall_and] at hl_entries
        simp only [List.foldr_cons, Checker.eval_ite, Checker.eval_eq, hcx,
          eval_literalKey hgood k p.1 hl_entries.1.1, eval_literalKey hgood v p.2 hl_entries.1.2,
          ih hl_entries.2, Checker.Value.ofBool, Checker.Value.asBool, List.lookup]
        dsimp only [modelOf, Checker.noDataModel]
        by_cases h : xv = p.1
        · subst h; simp
        · have hkv : keyValueOf k xv ≠ keyValueOf k p.1 := fun heq => h (keyValueOf_inj.1 heq)
          simp [hkv, beq_false_of_ne h]
  | eq a b iha ihb =>
    rename_i t
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    cases t with
    | set k =>
      simp only [printWith, Translation.Term.evalBound, valueOf]
      rw [Checker.eval_alwaysBool (by simp [Checker.alwaysBool])]
      show Checker.Value.bool _ = Checker.Value.bool _
      congr 1
      apply Bool.eq_iff_iff.2
      rw [← Checker.Holds, Checker.holds_forall, set_equiv_iff]
      constructor
      · intro hforall x
        have hsorted : (modelOf ls values).AllSorted [keyValueOf k x] [sortOfKey k] :=
          .cons (keyValueOf_sorted ls k x) .nil
        have hstep := hforall [keyValueOf k x] hsorted
        simp only [Checker.Env.setAll, Checker.holds_eq] at hstep
        have hok' := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
        have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
          fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
        have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
            (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
        rw [iha.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.1,
            ihb.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.2] at hstep
        simpa using hstep
      · intro heq as has
        cases has with
        | cons ha hrest =>
          cases hrest
          obtain ⟨x, rfl⟩ := (hasSort_key_iff ls k _).1 ha
          simp only [Checker.Env.setAll, Checker.holds_eq]
          have hok' := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
          have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
            fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
          have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
              (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
          rw [iha.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.1,
              ihb.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.2,
              heq x]
    | map k v =>
      simp only [printWith, Translation.Term.evalBound, valueOf]
      rw [Checker.eval_alwaysBool (by simp [Checker.alwaysBool])]
      show Checker.Value.bool _ = Checker.Value.bool _
      congr 1
      apply Bool.eq_iff_iff.2
      rw [← Checker.Holds, Checker.holds_forall, map_equiv_iff]
      constructor
      · intro hforall x
        have hsorted : (modelOf ls values).AllSorted [keyValueOf k x] [sortOfKey k] :=
          .cons (keyValueOf_sorted ls k x) .nil
        have hstep := hforall [keyValueOf k x] hsorted
        simp only [Checker.Env.setAll, Checker.holds_eq] at hstep
        have hok' := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
        have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
          fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
        have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
            (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
        rw [iha.2.2 k v rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.1,
            ihb.2.2 k v rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.2] at hstep
        exact keyValueOf_inj.1 hstep
      · intro heq as has
        cases has with
        | cons ha hrest =>
          cases hrest
          obtain ⟨x, rfl⟩ := (hasSort_key_iff ls k _).1 ha
          simp only [Checker.Env.setAll, Checker.holds_eq]
          have hok' := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
          have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
            fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
          have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
              (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
          rw [iha.2.2 k v rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.1,
              ihb.2.2 k v rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok' hallow' hev' hl.2,
              heq x]
    | bool | int | text | status | recordId =>
      simp only [printWith, Checker.eval_eq, Translation.Term.evalBound,
        iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
        ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
      show Checker.Value.bool _ = Checker.Value.bool _
      congr 1
      apply Bool.eq_iff_iff.2
      simp only [decide_eq_true_eq, ValueType.equiv]
      exact scalar_valueOf_inj rfl
  | lt a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_lt, Translation.Term.evalBound,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    rfl
  | add a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_add, Translation.Term.evalBound, List.map_cons, List.map_nil,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    show Checker.Value.int (_ + (_ + 0)) = Checker.Value.int (_ + _)
    simp only [Int.add_zero]; rfl
  | sub a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_sub, Translation.Term.evalBound,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    rfl
  | mul a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_mul, Translation.Term.evalBound, List.map_cons, List.map_nil,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    show Checker.Value.int (_ * (_ * 1)) = Checker.Value.int (_ * _)
    simp only [Int.mul_one]; rfl
  | neg a iha =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith] at hl
    simp only [printWith, Checker.eval_not, Translation.Term.evalBound,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl]
    rfl
  | conj a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_and, Translation.Term.evalBound, List.map_cons, List.map_nil,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    generalize Translation.Term.evalBound values benv a = x
    generalize Translation.Term.evalBound values benv b = y
    cases x <;> cases y <;> rfl
  | disj a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_or, Translation.Term.evalBound, List.map_cons, List.map_nil,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    generalize Translation.Term.evalBound values benv a = x
    generalize Translation.Term.evalBound values benv b = y
    cases x <;> cases y <;> rfl
  | implies a b iha ihb =>
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Checker.eval_implies, Translation.Term.evalBound,
      iha.1 rfl depth allowed bound bmap benv env hb hok hl.1,
      ihb.1 rfl depth allowed bound bmap benv env hb hok hl.2]
    rfl
  | ite c a b ihc iha ihb =>
    refine ⟨fun hs depth allowed bound bmap benv env hb hok hl => ?_, ?_, ?_⟩
    · simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
      simp only [printWith, Checker.eval_ite, Translation.Term.evalBound,
        ihc.1 rfl depth allowed bound bmap benv env hb hok hl.1.1,
        iha.1 hs depth allowed bound bmap benv env hb hok hl.1.2,
        ihb.1 hs depth allowed bound bmap benv env hb hok hl.2]
      generalize Translation.Term.evalBound values benv c = x
      cases x <;> rfl
    · intro k heq cx xv depth allowed bound bmap benv env hb hok hallow hcx hl
      cases heq
      simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
      simp only [printSetMemAux, Checker.eval_ite, Translation.Term.evalBound,
        ihc.1 rfl depth allowed bound bmap benv env hb hok hl.1.1,
        iha.2.1 k rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.1.2,
        ihb.2.1 k rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.2]
      generalize Translation.Term.evalBound values benv c = x
      cases x <;> rfl
    · intro k v heq cx xv depth allowed bound bmap benv env hb hok hallow hcx hl
      cases heq
      simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
      simp only [printMapSelectAux, Checker.eval_ite, Translation.Term.evalBound,
        ihc.1 rfl depth allowed bound bmap benv env hb hok hl.1.1,
        iha.2.2 k v rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.1.2,
        ihb.2.2 k v rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.2]
      generalize Translation.Term.evalBound values benv c = x
      cases x <;> rfl
  | bvar name k =>
    refine ⟨fun _ _ _ bound bmap benv env _ hok hl => ?_, (fun _ h => by cases k <;> cases h), (fun _ _ h => by cases k <;> cases h)⟩
    simp only [printWith, Translation.Term.evalBound, valueOf_key_toValue]
    cases hlk : lookupBind bmap name k with
    | some ct => exact hok.eval_ok name k ct hlk
    | none =>
      rw [hok.unbound_ok name k hlk]
      have hnb : bound.any (fun p => p.1 == name && p.2 == k) = false := by
        have hm := hok.bound_match name k
        rw [hlk] at hm
        exact hm.symm
      simp only [leavesWith, hnb, Bool.false_eq_true, ↓reduceIte] at hl
      exact eval_literalKey hgood k _ hl
  | setEmpty k =>
    refine ⟨(fun hs => by cases hs), ?_, (fun _ _ h => by cases h)⟩
    intro _ heq _ _ _ _ _ _ _ _ _ _ _ _ _; cases heq; rfl
  | setMem s x ihs ihx =>
    rename_i k
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    have hkx : isScalarType k.toValueType = true := by cases k <;> rfl
    have hx_eval : Checker.eval (modelOf ls values) (printWith depth bmap x) env =
        keyValueOf k (KeyType.ofValue (x.evalBound values benv)) := by
      rw [ihx.1 hkx depth allowed bound bmap benv env hb hok hl.2, valueOf_key_ofValue]
    have hx_allow : AllowedVars allowed (printWith depth bmap x) :=
      allowedVars_printWith_setMem_mapSelect.1 _ x depth allowed bmap hok.allowed_ok
    exact ihs.2.1 k rfl _ _ depth allowed bound bmap benv env hb hok hx_allow hx_eval hl.1
  | setAdd s y ihs ihy =>
    rename_i k
    refine ⟨(fun hs => by cases hs), ?_, (fun _ _ h => by cases h)⟩
    intro _ heq cx xv depth allowed bound bmap benv env hb hok hallow hcx hl
    cases heq
    letI := Translation.keyHasDecidableEq k
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    have hky : isScalarType k.toValueType = true := by cases k <;> rfl
    have hy_eval : Checker.eval (modelOf ls values) (printWith depth bmap y) env =
        keyValueOf k (KeyType.ofValue (y.evalBound values benv)) := by
      rw [ihy.1 hky depth allowed bound bmap benv env hb hok hl.2, valueOf_key_ofValue]
    simp only [printSetMemAux, Checker.eval_or, List.map_cons, List.map_nil, Checker.eval_eq, hcx, hy_eval,
      ihs.2.1 k rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.1,
      Translation.Term.evalBound, List.contains_cons, Checker.Value.ofBool, Checker.Value.asBool]
    show Checker.Value.bool _ = Checker.Value.bool _
    congr 1
    dsimp only [modelOf, Checker.noDataModel]
    by_cases h : xv = KeyType.ofValue (y.evalBound values benv)
    · rw [h]; simp
    · have hkv : keyValueOf k xv ≠ keyValueOf k (KeyType.ofValue (y.evalBound values benv)) :=
        fun heq => h (keyValueOf_inj.1 heq)
      simp [hkv, h]
  | setDel s y ihs ihy =>
    rename_i k
    refine ⟨(fun hs => by cases hs), ?_, (fun _ _ h => by cases h)⟩
    intro _ heq cx xv depth allowed bound bmap benv env hb hok hallow hcx hl
    cases heq
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    have hky : isScalarType k.toValueType = true := by cases k <;> rfl
    have hy_eval : Checker.eval (modelOf ls values) (printWith depth bmap y) env =
        keyValueOf k (KeyType.ofValue (y.evalBound values benv)) := by
      rw [ihy.1 hky depth allowed bound bmap benv env hb hok hl.2, valueOf_key_ofValue]
    simp only [printSetMemAux, Checker.eval_and, List.map_cons, List.map_nil, Checker.eval_not, Checker.eval_eq,
      hcx, hy_eval, ihs.2.1 k rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.1,
      Translation.Term.evalBound, Checker.Value.ofBool, Checker.Value.asBool]
    show Checker.Value.bool _ = Checker.Value.bool _
    congr 1
    dsimp only [modelOf, Checker.noDataModel]
    apply Bool.eq_iff_iff.2
    simp only [List.all_cons, List.all_nil, Bool.and_true, Bool.and_eq_true, Bool.not_eq_true',
      decide_eq_false_iff_not, List.contains_iff_mem, List.mem_filter, keyValueOf_inj]
    exact ⟨fun ⟨hne, hmem⟩ => ⟨hmem, hne⟩, fun ⟨hmem, hne⟩ => ⟨hne, hmem⟩⟩
  | setFilt s name pred ihs ihp =>
    rename_i k
    refine ⟨(fun hs => by cases hs), ?_, (fun _ _ h => by cases h)⟩
    intro _ heq cx xv depth allowed bound bmap benv env hb hok hallow hcx hl
    cases heq
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    have hok' := bindMapOk_cons hok name k xv cx hallow hcx
    simp only [printSetMemAux, Checker.eval_and, List.map_cons, List.map_nil,
      ihs.2.1 k rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.1,
      ihp.1 rfl depth allowed ((name, k) :: bound) ((name, k, cx) :: bmap) (benv.set name k xv) env hb hok' hl.2,
      Translation.Term.evalBound, valueOf, Checker.Value.asBool]
    show Checker.Value.bool _ = Checker.Value.bool _
    congr 1
    apply Bool.eq_iff_iff.2
    dsimp only [modelOf, Checker.noDataModel]
    simp [List.mem_filter]
  | mapEmpty k v =>
    refine ⟨(fun hs => by cases hs), (fun _ h => by cases h), ?_⟩
    intro _ _ heq _ _ _ _ _ _ _ _ _ _ _ _ hl
    cases heq
    simp only [printMapSelectAux, Translation.Term.evalBound, List.lookup, Option.getD_none]
    exact eval_literalKey hgood v _ hl
  | mapSelect m x ihm ihx =>
    rename_i k v
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases v <;> cases h), (fun _ _ h => by cases v <;> cases h)⟩
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    have hkx : isScalarType k.toValueType = true := by cases k <;> rfl
    have hx_eval : Checker.eval (modelOf ls values) (printWith depth bmap x) env =
        keyValueOf k (KeyType.ofValue (x.evalBound values benv)) := by
      rw [ihx.1 hkx depth allowed bound bmap benv env hb hok hl.2, valueOf_key_ofValue]
    have hx_allow : AllowedVars allowed (printWith depth bmap x) :=
      allowedVars_printWith_setMem_mapSelect.1 _ x depth allowed bmap hok.allowed_ok
    rw [printWith, Translation.Term.evalBound, valueOf_key_toValue]
    exact ihm.2.2 k v rfl _ _ depth allowed bound bmap benv env hb hok hx_allow hx_eval hl.1
  | mapStore m y val ihm ihy ihv =>
    rename_i k v
    refine ⟨(fun hs => by cases hs), (fun _ h => by cases h), ?_⟩
    intro _ _ heq cx xv depth allowed bound bmap benv env hb hok hallow hcx hl
    cases heq
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    have hky : isScalarType k.toValueType = true := by cases k <;> rfl
    have hkv : isScalarType v.toValueType = true := by cases v <;> rfl
    have hy_eval : Checker.eval (modelOf ls values) (printWith depth bmap y) env =
        keyValueOf k (KeyType.ofValue (y.evalBound values benv)) := by
      rw [ihy.1 hky depth allowed bound bmap benv env hb hok hl.1.2, valueOf_key_ofValue]
    have hv_eval : Checker.eval (modelOf ls values) (printWith depth bmap val) env =
        keyValueOf v (KeyType.ofValue (val.evalBound values benv)) := by
      rw [ihv.1 hkv depth allowed bound bmap benv env hb hok hl.2, valueOf_key_ofValue]
    simp only [printMapSelectAux, Checker.eval_ite, Checker.eval_eq, hcx, hy_eval, hv_eval,
      ihm.2.2 k v rfl cx xv depth allowed bound bmap benv env hb hok hallow hcx hl.1.1,
      Translation.Term.evalBound, List.lookup, Checker.Value.ofBool, Checker.Value.asBool]
    dsimp only [modelOf, Checker.noDataModel]
    by_cases h : xv = KeyType.ofValue (y.evalBound values benv)
    · rw [h]; simp
    · have hkv : keyValueOf k xv ≠ keyValueOf k (KeyType.ofValue (y.evalBound values benv)) :=
        fun heq => h (keyValueOf_inj.1 heq)
      simp [hkv, beq_false_of_ne h]
  | forAll s name body ihs ihb =>
    rename_i k
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    letI := Translation.keyHasDecidableEq k
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Translation.Term.evalBound, valueOf]
    rw [Checker.eval_alwaysBool (by simp [Checker.alwaysBool])]
    show Checker.Value.bool _ = Checker.Value.bool _
    congr 1
    apply Bool.eq_iff_iff.2
    rw [← Checker.Holds, Checker.holds_forall, List.all_eq_true]
    constructor
    · intro hforall x hx
      have hsorted : (modelOf ls values).AllSorted [keyValueOf k x] [sortOfKey k] :=
        .cons (keyValueOf_sorted ls k x) .nil
      have hstep := hforall [keyValueOf k x] hsorted
      simp only [Checker.Env.setAll, Checker.holds_implies] at hstep
      have hok1 := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
      have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
        fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
      have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
          (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
      have hok2 := bindMapOk_cons hok1 name k x (.var ⟨s!"q.{depth}", sortOfKey k⟩) hallow' hev'
      have hmem : Checker.Holds (modelOf ls values) (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x))
          (printSetMemAux (depth + 1) bmap s k rfl (.var ⟨s!"q.{depth}", sortOfKey k⟩)) := by
        rw [Checker.Holds, ihs.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok1 hallow' hev' hl.1]
        exact List.contains_iff_mem.2 hx
      have hbody := hstep hmem
      rw [Checker.Holds, ihb.1 rfl (depth + 1) _ ((name, k) :: bound) _ (benv.set name k x) _
        (belowDepth_cons hb) hok2 hl.2] at hbody
      exact hbody
    · intro hall as has
      cases has with
      | cons ha hrest =>
        cases hrest
        obtain ⟨x, rfl⟩ := (hasSort_key_iff ls k _).1 ha
        simp only [Checker.Env.setAll, Checker.holds_implies]
        intro hmem
        have hok1 := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
        have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
          fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
        have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
            (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
        have hok2 := bindMapOk_cons hok1 name k x (.var ⟨s!"q.{depth}", sortOfKey k⟩) hallow' hev'
        rw [Checker.Holds, ihs.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok1 hallow' hev' hl.1] at hmem
        have hx : x ∈ s.evalBound values benv := List.contains_iff_mem.1 hmem
        rw [Checker.Holds, ihb.1 rfl (depth + 1) _ ((name, k) :: bound) _ (benv.set name k x) _
          (belowDepth_cons hb) hok2 hl.2]
        exact hall x hx
  | exists_ s name body ihs ihb =>
    rename_i k
    refine ⟨fun _ depth allowed bound bmap benv env hb hok hl => ?_, (fun _ h => by cases h), (fun _ _ h => by cases h)⟩
    letI := Translation.keyHasDecidableEq k
    simp only [leavesWith, List.mem_append, or_imp, forall_and] at hl
    simp only [printWith, Translation.Term.evalBound, valueOf]
    rw [Checker.eval_alwaysBool (by simp [Checker.alwaysBool])]
    show Checker.Value.bool _ = Checker.Value.bool _
    congr 1
    apply Bool.eq_iff_iff.2
    rw [← Checker.Holds, Checker.holds_exists, List.any_eq_true]
    constructor
    · rintro ⟨as, has, hconj⟩
      cases has with
      | cons ha hrest =>
        cases hrest
        obtain ⟨x, rfl⟩ := (hasSort_key_iff ls k _).1 ha
        simp only [Checker.Env.setAll, Checker.holds_and, List.mem_cons, List.not_mem_nil, or_false,
          forall_eq_or_imp, forall_eq] at hconj
        have hok1 := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
        have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
          fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
        have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
            (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
        have hok2 := bindMapOk_cons hok1 name k x (.var ⟨s!"q.{depth}", sortOfKey k⟩) hallow' hev'
        have hmem := hconj.1
        rw [Checker.Holds, ihs.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok1 hallow' hev' hl.1] at hmem
        have hbody := hconj.2
        rw [Checker.Holds, ihb.1 rfl (depth + 1) _ ((name, k) :: bound) _ (benv.set name k x) _
          (belowDepth_cons hb) hok2 hl.2] at hbody
        exact ⟨x, List.contains_iff_mem.1 hmem, hbody⟩
    · rintro ⟨x, hx, hbody⟩
      refine ⟨[keyValueOf k x], .cons (keyValueOf_sorted ls k x) .nil, ?_⟩
      simp only [Checker.Env.setAll, Checker.holds_and, List.mem_cons, List.not_mem_nil, or_false,
        forall_eq_or_imp, forall_eq]
      have hok1 := bindMapOk_lift_env hb hok (sortOfKey k) (keyValueOf k x)
      have hallow' : AllowedVars (⟨s!"q.{depth}", sortOfKey k⟩ :: allowed) (.var ⟨s!"q.{depth}", sortOfKey k⟩) :=
        fun w hw => by simp [Checker.Term.freeVars] at hw; subst hw; exact List.mem_cons_self
      have hev' : Checker.eval (modelOf ls values) (.var ⟨s!"q.{depth}", sortOfKey k⟩)
          (env.set ⟨s!"q.{depth}", sortOfKey k⟩ (keyValueOf k x)) = keyValueOf k x := by simp [Checker.eval, Checker.Env.set]; rfl
      have hok2 := bindMapOk_cons hok1 name k x (.var ⟨s!"q.{depth}", sortOfKey k⟩) hallow' hev'
      refine ⟨?_, ?_⟩
      · rw [Checker.Holds, ihs.2.1 k rfl _ x (depth + 1) _ bound bmap benv _ (belowDepth_cons hb) hok1 hallow' hev' hl.1]
        exact List.contains_iff_mem.2 hx
      · rw [Checker.Holds, ihb.1 rfl (depth + 1) _ ((name, k) :: bound) _ (benv.set name k x) _
          (belowDepth_cons hb) hok2 hl.2]
        exact hbody
  | closed term iht =>
    refine ⟨fun hs depth allowed _ _ _ env hb _ hl => ?_, ?_, ?_⟩
    · exact iht.1 hs depth allowed [] [] BoundEnv.empty env hb (bindMapOk_empty env allowed) hl
    · intro k heq cx xv depth allowed _ _ _ env hb _ hallow hcx hl
      cases heq
      exact iht.2.1 k rfl cx xv depth allowed [] [] BoundEnv.empty env hb (bindMapOk_empty env allowed) hallow hcx hl
    · intro k v heq cx xv depth allowed _ _ _ env hb _ hallow hcx hl
      cases heq
      exact iht.2.2 k v rfl cx xv depth allowed [] [] BoundEnv.empty env hb (bindMapOk_empty env allowed) hallow hcx hl

/-- **A printed question has the question's value**, in the model an assignment gives. -/
theorem eval_print {env : Checker.Env (modelOf ls values)}
    (hgood : namesAreGood ls = true) (q : Question) (hl : ∀ l ∈ leaves q, l ∈ ls) :
    Checker.eval (modelOf ls values) (print q) env = valueOf .bool (q.eval values) := by
  rw [← Translation.Term.evalBound_empty]
  exact (eval_printWith_all hgood q).1 rfl 0 [] [] [] BoundEnv.empty env ((fun _ h => by cases h))
    (bindMapOk_empty env []) hl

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
      · intro heq; simp [Leaf.value] at heq; cases heq; exact hne rfl
      · intro heq; simp [Leaf.value] at heq; cases heq; exact hne rfl
      · intro heq; simp [Leaf.value] at heq; cases heq; exact hne rfl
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

/-- A trivially true conclusion in an implication needs no solver proof. -/
theorem valid_implies_true {hyp : Question} :
    Question.Valid (.implies hyp (.const true)) := by
  intro values
  simp [Translation.Term.eval]

/-- Splitting a conjunction in an implication's conclusion: proving `hyp → a` and `hyp → b`
separately proves `hyp → (a ∧ b)`. -/
theorem valid_implies_conj {hyp a b : Question}
    (ha : Question.Valid (.implies hyp a))
    (hb : Question.Valid (.implies hyp b)) :
    Question.Valid (.implies hyp (.conj a b)) := by
  intro values
  have hav := ha values
  have hbv := hb values
  simp only [Translation.Term.eval, Bool.or_eq_true, Bool.not_eq_true', Bool.and_eq_true] at hav hbv ⊢
  cases hv : hyp.eval values <;> simp_all

/-- Splitting a conjunction under a universal quantifier in an implication's conclusion:
proving `hyp → ∀ x ∈ s, a` and `hyp → ∀ x ∈ s, b` proves `hyp → ∀ x ∈ s, (a ∧ b)`. -/
theorem valid_implies_forAll_conj {k : KeyType} {hyp : Question}
    {s : Translation.Term (.set k)} {name : String} {a b : Question}
    (ha : Question.Valid (.implies hyp (.forAll s name a)))
    (hb : Question.Valid (.implies hyp (.forAll s name b))) :
    Question.Valid (.implies hyp (.forAll s name (.conj a b))) := by
  intro values
  have hav := ha values
  have hbv := hb values
  simp only [Translation.Term.eval, Translation.Term.evalBound, Bool.or_eq_true, Bool.not_eq_true',
    List.all_eq_true, Bool.and_eq_true] at hav hbv ⊢
  cases hv : hyp.eval values
  · exact Or.inl rfl
  · right
    intro x hx
    exact ⟨hav.resolve_left (by simp [hv]) x hx, hbv.resolve_left (by simp [hv]) x hx⟩

/-- Left conjunct of a split implication conclusion (`hyp → (a ∧ b)` or `hyp → ∀ x ∈ s, (a ∧ b)`). -/
def leftConj : Question → Question
  | .implies hyp (.conj a _) => .implies hyp a
  | .implies hyp (.forAll s name (.conj a _)) => .implies hyp (.forAll s name a)
  | q => q

/-- Right conjunct of a split implication conclusion (`hyp → (a ∧ b)` or `hyp → ∀ x ∈ s, (a ∧ b)`). -/
def rightConj : Question → Question
  | .implies hyp (.conj _ b) => .implies hyp b
  | .implies hyp (.forAll s name (.conj _ b)) => .implies hyp (.forAll s name b)
  | q => q

/-- Proving both halves of a split implication conclusion proves the original question. -/
theorem valid_of_split {q : Question}
    (hl : Question.Valid (leftConj q)) (hr : Question.Valid (rightConj q)) :
    Question.Valid q := by
  unfold leftConj at hl
  unfold rightConj at hr
  split at hl
  · exact valid_implies_conj hl hr
  · exact valid_implies_forAll_conj hl hr
  · exact hl

/-- Combining two already-proved single-record rules on the same record type into their conjunction. -/
theorem single_record_conj_holds {app : Translation.App} {recordType : String}
    {h1 h2 p1 p2 : Translation.Expr Translation.OneRecord .bool}
    (H1 : Translation.Rule.HoldsOnEveryRun app (.singleRecord recordType h1 p1))
    (H2 : Translation.Rule.HoldsOnEveryRun app (.singleRecord recordType h2 p2)) :
    Translation.Rule.HoldsOnEveryRun app (.singleRecord recordType (.and h1 h2) (.literal true)) := by
  intro run n id row stored
  simp only [Translation.Expr.eval, Bool.and_eq_true]
  exact ⟨H1 run n id row stored, H2 run n id row stored⟩

/-- If `helper` is already proved to hold on every run of `app`, and every action on `recordType`
preserves `holds` assuming `holds ∧ helper` before (`leftConj (keepsFact (.and holds helper) action)`),
then `holds` holds on every run of `app` without re-proving `helper`. -/
theorem single_record_holds_with_proved_helper {app : Translation.App} {recordType : String}
    {holds helper helperProof : Translation.Expr Translation.OneRecord .bool}
    (hhelper : Translation.Rule.HoldsOnEveryRun app (.singleRecord recordType helper helperProof))
    (questions : List Question)
    (htranslated : Translation.questionsFor app (.singleRecord recordType holds helper) = some questions)
    (hstep : ∀ q ∈ questions, Question.Valid (leftConj q)) :
    Translation.Rule.HoldsOnEveryRun app (.singleRecord recordType holds helper) := by
  simp only [Translation.questionsFor, Option.some.injEq] at htranslated
  subst htranslated
  intro run n id row stored
  induction n generalizing id row with
  | zero => simp [Translation.worldAt, Translation.World.empty] at stored
  | succ n ih =>
    simp only [Translation.worldAt] at stored
    rcases Translation.step_writes_at_most_one_row app (Translation.worldAt app run n) (run n) with
      same | ⟨move, view, attempted, allowed, written⟩
    · rw [same] at stored
      exact ih id row stored
    · rw [written] at stored
      by_cases here : recordType = move.action.recordType ∧ id = move.target
      · obtain ⟨sameType, sameId⟩ := here
        subst sameId
        rw [sameType, Translation.writing_a_row_reads_back] at stored
        obtain ⟨before, starts, isView, goes⟩ := Translation.allowed_view_is_the_moves_view allowed
        subst isView
        simp only [Option.some.injEq] at stored
        subst stored
        have hact := Translation.attempted_action_is_asked_about attempted sameType
        have hq : Question.Valid (leftConj (Translation.keepsFact (.and holds helper) move.action)) :=
          hstep _ (List.mem_map.mpr ⟨move.action, hact, rfl⟩)
        have seen := Translation.allowed_move_meets_the_question move.action
          ((Translation.worldAt app run n).records move.action.recordType move.target)
          before Translation.blankRow move.input move.context starts goes
        have answer := hq (Translation.assignmentFor before Translation.blankRow move.input move.context)
        have assumed :
            (Translation.assumingBefore move.action
              (Translation.factAbout Translation.movedRecord (.and holds helper))).eval
              (Translation.assignmentFor before Translation.blankRow move.input move.context) = true :=
          Translation.assumption_is_met starts fun storedIsBefore => by
            rw [Translation.fact_about_means_the_fact, Translation.moved_record_reads_the_moved_row]
            simp only [Translation.Expr.eval, Bool.and_eq_true]
            have hrec : (Translation.worldAt app run n).records recordType move.target = some before := by
              rw [sameType]; exact storedIsBefore
            exact ⟨ih move.target before hrec, hhelper run n move.target before hrec⟩
        have concluded := Translation.conclusion_of_implication answer
          (Translation.both_parts_of_conjunction assumed seen.allowed)
        change (Translation.factAbout (Translation.termsAfter move.action (Translation.recordBefore move.action)) holds).eval _ = true at concluded
        rw [Translation.fact_about_means_the_fact, Translation.row_after_through_the_question seen] at concluded
        exact concluded
      · rw [Translation.writing_a_row_leaves_the_others _ _ _ _ _ _ here] at stored
        exact ih id row stored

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
