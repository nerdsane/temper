import Checker.Rules.Common

/-!
# Linear integer arithmetic

Named after cvc5's: `arith_poly_norm`, `arith_poly_norm_rel`, `arith_sum_ub`, `arith_mult_pos`,
`arith_mult_neg`, `int_tight_ub`, `int_tight_lb`, `evaluate` and `distinct_values`. Only `Int`
is here: no `Real`, and a product of two terms that are not constants is an opaque atom.
-/

namespace Checker

/-! ## Linear forms -/

/-- `const + c₁·a₁ + … + cₙ·aₙ`, where each atom `aᵢ` is a term arithmetic does not look into. -/
structure LinearForm where
  const : Int
  atoms : List (Term × Int)

namespace LinearForm

def addAtom : List (Term × Int) → Term → Int → List (Term × Int)
  | [], a, k => [(a, k)]
  | (b, j) :: rest, a, k =>
      if a = b then (b, j + k) :: rest else (b, j) :: addAtom rest a k

def add (f g : LinearForm) : LinearForm :=
  ⟨f.const + g.const, g.atoms.foldl (fun acc p => addAtom acc p.1 p.2) f.atoms⟩

def scale (k : Int) (f : LinearForm) : LinearForm :=
  ⟨k * f.const, f.atoms.map fun p => (p.1, k * p.2)⟩

/-- A product is linear when at most one side has atoms. -/
def mul? (f g : LinearForm) : Option LinearForm :=
  if f.atoms.isEmpty then some (g.scale f.const)
  else if g.atoms.isEmpty then some (f.scale g.const)
  else none

def isZero (f : LinearForm) : Bool :=
  f.const == 0 && f.atoms.all (·.2 == 0)

end LinearForm

mutual
  /-- The linear form of a term. Anything but arithmetic on integers is an atom. -/
  def linearForm : Term → LinearForm
    | .int n => ⟨n, []⟩
    | .app .add ts => sumForm ts
    | .app .mul ts => (productForm ts).getD ⟨0, [(.app .mul ts, 1)]⟩
    | .app .sub ts => (differenceForm ts).getD ⟨0, [(.app .sub ts, 1)]⟩
    | .app .neg ts => ((onlyForm ts).map (·.scale (-1))).getD ⟨0, [(.app .neg ts, 1)]⟩
    | t => ⟨0, [(t, 1)]⟩

  def sumForm : List Term → LinearForm
    | [] => ⟨0, []⟩
    | t :: ts => (linearForm t).add (sumForm ts)

  def productForm : List Term → Option LinearForm
    | [] => some ⟨1, []⟩
    | t :: ts =>
        match productForm ts with
        | some g => (linearForm t).mul? g
        | none => none

  /-- `a - b` for an argument list `[a, b]`. -/
  def differenceForm : List Term → Option LinearForm
    | [] => none
    | a :: rest => (onlyForm rest).map fun g => (linearForm a).add (g.scale (-1))

  /-- The form of the one term in a list of one. -/
  def onlyForm : List Term → Option LinearForm
    | [] => none
    | b :: rest =>
        match rest with
        | [] => some (linearForm b)
        | _ :: _ => none
end

section Meaning

variable {sig : Signature} (m : Model sig) (env : Env m)

noncomputable def atomsValue (atoms : List (Term × Int)) : Int :=
  atoms.foldr (fun p acc => p.2 * (eval m p.1 env).asInt + acc) 0

noncomputable def formValue (f : LinearForm) : Int := f.const + atomsValue m env f.atoms

variable {m env}

theorem atomsValue_addAtom (a : Term) (k : Int) : ∀ atoms : List (Term × Int),
    atomsValue m env (LinearForm.addAtom atoms a k) =
      atomsValue m env atoms + k * (eval m a env).asInt
  | [] => by simp [LinearForm.addAtom, atomsValue]
  | (b, j) :: rest => by
      simp only [LinearForm.addAtom]
      split
      · rename_i he; subst he
        simp only [atomsValue, List.foldr_cons, Int.add_mul]; omega
      · have ih := atomsValue_addAtom a k rest
        simp only [atomsValue, List.foldr_cons] at ih ⊢
        omega

theorem atomsValue_foldl (g : List (Term × Int)) : ∀ acc : List (Term × Int),
    atomsValue m env (g.foldl (fun acc p => LinearForm.addAtom acc p.1 p.2) acc) =
      atomsValue m env acc + atomsValue m env g := by
  induction g with
  | nil => intro acc; simp [atomsValue]
  | cons p rest ih =>
      intro acc
      simp only [List.foldl_cons, ih, atomsValue_addAtom]
      simp only [atomsValue, List.foldr_cons]
      omega

@[simp] theorem formValue_add (f g : LinearForm) :
    formValue m env (f.add g) = formValue m env f + formValue m env g := by
  simp only [formValue, LinearForm.add, atomsValue_foldl]; omega

theorem atomsValue_scale (k : Int) : ∀ atoms : List (Term × Int),
    atomsValue m env (atoms.map fun p => (p.1, k * p.2)) = k * atomsValue m env atoms
  | [] => by simp [atomsValue]
  | p :: rest => by
      have ih := atomsValue_scale k rest
      simp only [atomsValue, List.map_cons, List.foldr_cons] at ih ⊢
      rw [ih, Int.mul_add, Int.mul_assoc]

@[simp] theorem formValue_scale (k : Int) (f : LinearForm) :
    formValue m env (f.scale k) = k * formValue m env f := by
  simp only [formValue, LinearForm.scale, atomsValue_scale, Int.mul_add]

theorem atoms_empty_value {f : LinearForm} (h : f.atoms.isEmpty = true) :
    formValue m env f = f.const := by
  cases f with
  | mk c atoms =>
      cases atoms with
      | nil => simp [formValue, atomsValue]
      | cons _ _ => simp at h

theorem formValue_mul {f g r : LinearForm} (h : f.mul? g = some r) :
    formValue m env r = formValue m env f * formValue m env g := by
  unfold LinearForm.mul? at h
  split at h
  · rename_i he
    simp only [Option.some.injEq] at h; subst h
    rw [formValue_scale, atoms_empty_value he]
  · split at h
    · rename_i he
      simp only [Option.some.injEq] at h; subst h
      rw [formValue_scale, atoms_empty_value he, Int.mul_comm]
    · simp at h

theorem isZero_value {f : LinearForm} (h : f.isZero = true) : formValue m env f = 0 := by
  cases f with
  | mk c atoms =>
      simp only [LinearForm.isZero, Bool.and_eq_true, beq_iff_eq] at h
      obtain ⟨hc, ha⟩ := h
      simp only [formValue, hc, Int.zero_add]
      induction atoms with
      | nil => rfl
      | cons p rest ih =>
          simp only [List.all_cons, Bool.and_eq_true, beq_iff_eq] at ha
          simp only [atomsValue, List.foldr_cons] at ih ⊢
          rw [ih ha.2, ha.1]
          simp

mutual
  /-- A term's linear form has the term's value. -/
  theorem linearForm_value : ∀ t : Term, formValue m env (linearForm t) = (eval m t env).asInt
    | .var _ | .bool _ | .bind _ _ _ => by
        simp [linearForm, formValue, atomsValue]
    | .int n => by simp [linearForm, formValue, atomsValue]
    | .app h ts => by
        cases h
        case add =>
          simp only [linearForm, eval_add, Value.asInt_ofInt]
          exact sumForm_value ts
        case mul =>
          simp only [linearForm, eval_mul, Value.asInt_ofInt]
          cases hp : productForm ts with
          | none => simp [formValue, atomsValue]
          | some f => simpa using productForm_value ts hp
        case sub =>
          simp only [linearForm]
          cases hd : differenceForm ts with
          | none => simp [formValue, atomsValue]
          | some f => simpa using differenceForm_value ts hd
        case neg =>
          simp only [linearForm]
          cases ho : onlyForm ts with
          | none => simp [formValue, atomsValue]
          | some f =>
              obtain ⟨b, rfl, hb⟩ := onlyForm_value ts ho
              simp [hb]
        all_goals simp [linearForm, formValue, atomsValue]

  theorem sumForm_value : ∀ ts : List Term,
      formValue m env (sumForm ts) = Head.sumOf m (ts.map (eval m · env))
    | [] => by simp [sumForm, formValue, atomsValue, Head.sumOf]
    | t :: ts => by
        have ih := sumForm_value ts
        simp only [Head.sumOf] at ih
        simp only [sumForm, formValue_add, linearForm_value t, ih, Head.sumOf,
          List.map_cons, List.foldr_cons]

  theorem productForm_value : ∀ (ts : List Term) {f : LinearForm}, productForm ts = some f →
      formValue m env f = Head.productOf m (ts.map (eval m · env))
    | [], f, h => by
        simp only [productForm, Option.some.injEq] at h; subst h
        simp [formValue, atomsValue, Head.productOf]
    | t :: ts, f, h => by
        simp only [productForm] at h
        split at h
        · rename_i g hg
          rw [formValue_mul h, linearForm_value t, productForm_value ts hg]
          simp [Head.productOf]
        · simp at h

  theorem differenceForm_value : ∀ (ts : List Term) {f : LinearForm},
      differenceForm ts = some f → formValue m env f = (eval m (.app .sub ts) env).asInt
    | [], f, h => by simp [differenceForm] at h
    | a :: rest, f, h => by
        simp only [differenceForm, Option.map_eq_some_iff] at h
        obtain ⟨g, hg, rfl⟩ := h
        obtain ⟨b, rfl, hb⟩ := onlyForm_value rest hg
        simp only [formValue_add, formValue_scale, linearForm_value a, hb, eval_sub,
          Value.asInt_ofInt]
        omega

  theorem onlyForm_value : ∀ (ts : List Term) {f : LinearForm}, onlyForm ts = some f →
      ∃ b, ts = [b] ∧ formValue m env f = (eval m b env).asInt
    | [], f, h => by simp [onlyForm] at h
    | b :: rest, f, h => by
        cases rest with
        | nil =>
            simp only [onlyForm, Option.some.injEq] at h; subst h
            exact ⟨b, rfl, linearForm_value b⟩
        | cons _ _ => simp [onlyForm] at h
end

end Meaning

/-- `a = b` when `a - b` has the linear form zero: both sides are the same polynomial. -/
def arithPolyNorm : RuleFn
  | sig, [], [.eq a b] =>
      if sortOf sig a = some .int ∧ sortOf sig b = some .int ∧
          (linearForm (.sub a b)).isZero
      then some (.eq a b) else none
  | _, _, _ => none

theorem arithPolyNorm_is_sound : Sound arithPolyNorm := by
  open_rule arithPolyNorm
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i a b hc'
    obtain ⟨ha, hb, hz⟩ := hc'
    have hv := isZero_value (m := m) (env := env) hz
    rw [linearForm_value] at hv
    simp only [eval_sub, Value.asInt_ofInt] at hv
    simp only [holds_eq]
    rw [eval_int_of_sort m hEnv ha, eval_int_of_sort m hEnv hb]
    have : (eval m a env).asInt = (eval m b env).asInt := by omega
    simp [this]
  · simp at h

/-- Whether a relation is kept by the constants of a scaled equation: for an order, both
constants have one sign, and for `=`, neither is zero. -/
def relationKeptBy : Head → Int → Int → Bool
  | .lt, cx, cy | .le, cx, cy | .gt, cx, cy | .ge, cx, cy =>
      (cx > 0 && cy > 0) || (cx < 0 && cy < 0)
  | .eq, cx, cy => cx != 0 && cy != 0
  | _, _, _ => false

theorem sign_of_scaled_equal {cx cy u v : Int} (h : cx * u = cy * v)
    (hc : (cx > 0 ∧ cy > 0) ∨ (cx < 0 ∧ cy < 0)) : (u < 0 ↔ v < 0) ∧ (u = 0 ↔ v = 0) := by
  have hmulpos {a b : Int} : a > 0 → b > 0 → a * b > 0 := Int.mul_pos
  have hmulneg {a b : Int} : a > 0 → b < 0 → a * b < 0 := Int.mul_neg_of_pos_of_neg
  have hnegneg {a b : Int} : a < 0 → b < 0 → a * b > 0 := Int.mul_pos_of_neg_of_neg
  have hnegpos {a b : Int} : a < 0 → b > 0 → a * b < 0 := Int.mul_neg_of_neg_of_pos
  rcases hc with ⟨hx, hy⟩ | ⟨hx, hy⟩ <;>
    rcases Int.lt_trichotomy u 0 with hu | hu | hu <;>
    rcases Int.lt_trichotomy v 0 with hv | hv | hv <;>
    first
    | (constructor <;> constructor <;> intros <;> omega)
    | (exfalso
       first
       | (subst hu; subst hv; omega)
       | (subst hu
          first
          | (have := hmulneg hy hv; simp at h; omega)
          | (have := hmulpos hy hv; simp at h; omega)
          | (have := hnegneg hy hv; simp at h; omega)
          | (have := hnegpos hy hv; simp at h; omega))
       | (subst hv
          first
          | (have := hmulneg hx hu; simp at h; omega)
          | (have := hmulpos hx hu; simp at h; omega)
          | (have := hnegneg hx hu; simp at h; omega)
          | (have := hnegpos hx hu; simp at h; omega))
       | (first
          | (have h1 := hmulneg hx hu; have h2 := hmulpos hy hv; omega)
          | (have h1 := hmulpos hx hu; have h2 := hmulneg hy hv; omega)
          | (have h1 := hnegneg hx hu; have h2 := hnegpos hy hv; omega)
          | (have h1 := hnegpos hx hu; have h2 := hnegneg hy hv; omega)))

theorem scaled_nonzero_zero {cx cy u v : Int} (h : cx * u = cy * v)
    (hx : cx ≠ 0) (hy : cy ≠ 0) : u = 0 ↔ v = 0 := by
  constructor
  · intro hu
    subst hu
    simp only [Int.mul_zero] at h
    rcases Int.mul_eq_zero.1 h.symm with h' | h'
    · exact (hy h').elim
    · exact h'
  · intro hv
    subst hv
    simp only [Int.mul_zero] at h
    rcases Int.mul_eq_zero.1 h with h' | h'
    · exact (hx h').elim
    · exact h'

/-- `cx·(x₁ - x₂) = cy·(y₁ - y₂)` gives `(x₁ ⋈ x₂) = (y₁ ⋈ y₂)`, for a relation `⋈` the constants
keep. -/
def arithPolyNormRel : RuleFn
  | sig, [.eq (.app .mul [.int cx, .app .sub [x₁, x₂]]) (.app .mul [.int cy, .app .sub [y₁, y₂]])],
      [.eq (.app r [x₁', x₂']) (.app r' [y₁', y₂'])] =>
      if x₁' = x₁ ∧ x₂' = x₂ ∧ y₁' = y₁ ∧ y₂' = y₂ ∧ r' = r ∧ relationKeptBy r cx cy ∧
          sortOf sig x₁ = some .int ∧ sortOf sig x₂ = some .int ∧
          sortOf sig y₁ = some .int ∧ sortOf sig y₂ = some .int
      then some (.eq (.app r [x₁, x₂]) (.app r [y₁, y₂])) else none
  | _, _, _ => none

theorem arithPolyNormRel_is_sound : Sound arithPolyNormRel := by
  open_rule arithPolyNormRel
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i cx x₁' x₂' cy y₁' y₂' r' x₁ x₂ r y₁ y₂ hcond
    obtain ⟨rfl, rfl, rfl, rfl, rfl, hkept, hx1, hx2, hy1, hy2⟩ := hcond
    simp only [holds_eq] at hp
    simp only [eval_mul, eval_sub, Head.productOf, List.map_cons, List.map_nil, List.foldr_cons,
      List.foldr_nil, Value.asInt_ofInt, eval_int, Int.mul_one] at hp
    have hp' : cx * ((eval m x₁ env).asInt - (eval m x₂ env).asInt) =
        cy * ((eval m y₁ env).asInt - (eval m y₂ env).asInt) := by
      simpa using hp
    generalize hu : (eval m x₁ env).asInt - (eval m x₂ env).asInt = u at hp'
    generalize hv : (eval m y₁ env).asInt - (eval m y₂ env).asInt = v at hp'
    simp only [holds_eq]
    cases r <;> simp only [relationKeptBy, Bool.false_eq_true] at hkept
    case eq =>
      simp only [bne_iff_ne, Bool.and_eq_true] at hkept
      have hzero := scaled_nonzero_zero hp' hkept.1 hkept.2
      rw [eval_eq, eval_eq, eval_int_of_sort m hEnv hx1, eval_int_of_sort m hEnv hx2,
        eval_int_of_sort m hEnv hy1, eval_int_of_sort m hEnv hy2]
      have : (eval m x₁ env).asInt = (eval m x₂ env).asInt ↔
          (eval m y₁ env).asInt = (eval m y₂ env).asInt := by omega
      simp [this]
    all_goals
      have hsign : (cx > 0 ∧ cy > 0) ∨ (cx < 0 ∧ cy < 0) := by
        simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq] at hkept
        exact hkept
      obtain ⟨hneg, hzero⟩ := sign_of_scaled_equal hp' hsign
      simp only [eval_lt, eval_le, eval_gt, eval_ge, Value.scalar.injEq, Scalar.bool.injEq,
        decide_eq_decide]
      omega
  · simp at h

/-! ## Adding bounds -/

/-- What summing a list of bounds gives: whether it is strict, and both sides' terms. -/
def sumOfBounds : List Term → Option (Bool × List Term × List Term)
  | [] => some (false, [], [])
  | p :: rest =>
      match p, sumOfBounds rest with
      | .lt a b, some (_, as, bs) => some (true, a :: as, b :: bs)
      | .le a b, some (s, as, bs) => some (s, a :: as, b :: bs)
      | .eq a b, some (s, as, bs) => some (s, a :: as, b :: bs)
      | _, _ => none

theorem sumOfBounds_value {sig : Signature} {m : Model sig} {env : Env m} (ps : List Term) :
    ∀ {strict : Bool} {as bs : List Term},
      sumOfBounds ps = some (strict, as, bs) → (∀ p ∈ ps, Holds m env p) →
      Head.sumOf m (as.map (eval m · env)) ≤ Head.sumOf m (bs.map (eval m · env)) ∧
      (strict = true → Head.sumOf m (as.map (eval m · env)) < Head.sumOf m (bs.map (eval m · env))) := by
  induction ps with
  | nil =>
      intro strict as bs h _
      simp only [sumOfBounds, Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl, rfl⟩ := h
      simp [Head.sumOf]
  | cons p rest ih =>
      intro strict as bs h hp
      simp only [List.mem_cons, forall_eq_or_imp] at hp
      obtain ⟨hhead, htail⟩ := hp
      simp only [sumOfBounds] at h
      split at h
      · rename_i a b s as' bs' _ hr
        simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl, rfl⟩ := h
        obtain ⟨hle, _⟩ := ih hr htail
        simp only [holds_lt] at hhead
        simp only [Head.sumOf, List.map_cons, List.foldr_cons] at hle ⊢
        omega
      · rename_i a b s as' bs' _ hr
        simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl, rfl⟩ := h
        obtain ⟨hle, hlt⟩ := ih hr htail
        simp only [holds_le] at hhead
        simp only [Head.sumOf, List.map_cons, List.foldr_cons] at hle hlt ⊢
        refine ⟨by omega, fun hs => ?_⟩
        have := hlt hs
        omega
      · rename_i a b s as' bs' _ hr
        simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl, rfl⟩ := h
        obtain ⟨hle, hlt⟩ := ih hr htail
        simp only [holds_eq] at hhead
        have hint := congrArg Value.asInt hhead
        simp only [Head.sumOf, List.map_cons, List.foldr_cons] at hle hlt ⊢
        refine ⟨by omega, fun hs => ?_⟩
        have := hlt hs
        omega
      · simp at h

/-- Bounds add up: `aᵢ ⋈ bᵢ` give `a₁ + … + aₙ ≤ b₁ + … + bₙ`, strict if any bound is. -/
def arithSumUb : RuleFn
  | _, ps, [] =>
      (sumOfBounds ps).map fun r =>
        if r.1 then .lt (.add r.2.1) (.add r.2.2) else .le (.add r.2.1) (.add r.2.2)
  | _, _, _ => none

theorem arithSumUb_is_sound : Sound arithSumUb := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold arithSumUb at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨⟨strict, as, bs⟩, hsum, rfl⟩ := h
    obtain ⟨hle, hlt⟩ := sumOfBounds_value _ hsum hp
    cases strict
    · simpa using hle
    · simpa using hlt rfl
  · simp at h

/-! ## Multiplying a relation by a constant -/

/-- The relation `⋈` between `a` and `b` after multiplying both by `k`, when `k`'s sign is `pos`.-/
def scaledRelation (pos : Bool) (k : Term) : Term → Option Term
  | .app .eq [a, b] => some (.eq (.mul [k, a]) (.mul [k, b]))
  | .app .lt [a, b] =>
      some (if pos then .lt (.mul [k, a]) (.mul [k, b]) else .gt (.mul [k, a]) (.mul [k, b]))
  | .app .le [a, b] =>
      some (if pos then .le (.mul [k, a]) (.mul [k, b]) else .ge (.mul [k, a]) (.mul [k, b]))
  | .app .gt [a, b] =>
      some (if pos then .gt (.mul [k, a]) (.mul [k, b]) else .lt (.mul [k, a]) (.mul [k, b]))
  | .app .ge [a, b] =>
      some (if pos then .ge (.mul [k, a]) (.mul [k, b]) else .le (.mul [k, a]) (.mul [k, b]))
  | _ => none

theorem productOf_two {sig : Signature} {m : Model sig} {env : Env m} (k a : Term) :
    (eval m (.mul [k, a]) env).asInt = (eval m k env).asInt * (eval m a env).asInt := by
  simp [Head.productOf]

theorem holds_scaled_pos {sig : Signature} {m : Model sig} {env : Env m} {k f g : Term}
    (hg : scaledRelation true k f = some g) (hk : (eval m k env).asInt > 0)
    (hf : Holds m env f) : Holds m env g := by
  have hlt {a b : Int} (h : a < b) := Int.mul_lt_mul_of_pos_left h hk
  have hle {a b : Int} (h : a ≤ b) := Int.mul_le_mul_of_nonneg_left h (Int.le_of_lt hk)
  unfold scaledRelation at hg
  split at hg <;> (try simp only [ite_true, Option.some.injEq] at hg) <;>
    try (exact absurd hg (by simp))
  all_goals subst hg
  · simp only [holds_eq] at hf ⊢; simp [hf]
  · simp only [holds_lt, productOf_two] at hf ⊢; exact hlt hf
  · simp only [holds_le, productOf_two] at hf ⊢; exact hle hf
  · simp only [holds_gt, productOf_two] at hf ⊢; exact hlt hf
  · simp only [holds_ge, productOf_two] at hf ⊢; exact hle hf

theorem holds_scaled_neg {sig : Signature} {m : Model sig} {env : Env m} {k f g : Term}
    (hg : scaledRelation false k f = some g) (hk : (eval m k env).asInt < 0)
    (hf : Holds m env f) : Holds m env g := by
  have hlt {a b : Int} (h : a < b) := Int.mul_lt_mul_of_neg_left h hk
  have hle {a b : Int} (h : a ≤ b) := Int.mul_le_mul_of_nonpos_left (Int.le_of_lt hk) h
  unfold scaledRelation at hg
  split at hg <;> (try simp only [Bool.false_eq_true, ite_false, Option.some.injEq] at hg) <;>
    try (exact absurd hg (by simp))
  all_goals subst hg
  · simp only [holds_eq] at hf ⊢; simp [hf]
  · simp only [holds_lt, holds_gt, productOf_two] at hf ⊢; exact hlt hf
  · simp only [holds_le, holds_ge, productOf_two] at hf ⊢; exact hle hf
  · simp only [holds_lt, holds_gt, productOf_two] at hf ⊢; exact hlt hf
  · simp only [holds_le, holds_ge, productOf_two] at hf ⊢; exact hle hf

/-- `k > 0` and `a ⋈ b` give `k·a ⋈ k·b` -/
def arithMultPos : RuleFn
  | _, [], [k, f] =>
      (scaledRelation true k f).map fun g => .implies (.and [.gt k (.int 0), f]) g
  | _, _, _ => none

theorem arithMultPos_is_sound : Sound arithMultPos := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold arithMultPos at h
  split at h
  · rename_i k f
    simp only [Option.map_eq_some_iff] at h
    obtain ⟨g, hg, rfl⟩ := h
    simp only [holds_implies, holds_and, List.mem_cons, List.not_mem_nil, or_false,
      forall_eq_or_imp, forall_eq, holds_gt, eval_int, Value.asInt_ofInt]
    exact fun ⟨hk, hf⟩ => holds_scaled_pos hg hk hf
  · simp at h

/-- `k < 0` and `a ⋈ b` give `k·a ⋈' k·b`, with the relation turned round -/
def arithMultNeg : RuleFn
  | _, [], [k, f] =>
      (scaledRelation false k f).map fun g => .implies (.and [.lt k (.int 0), f]) g
  | _, _, _ => none

theorem arithMultNeg_is_sound : Sound arithMultNeg := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold arithMultNeg at h
  split at h
  · rename_i k f
    simp only [Option.map_eq_some_iff] at h
    obtain ⟨g, hg, rfl⟩ := h
    simp only [holds_implies, holds_and, List.mem_cons, List.not_mem_nil, or_false,
      forall_eq_or_imp, forall_eq, holds_lt, eval_int, Value.asInt_ofInt]
    exact fun ⟨hk, hf⟩ => holds_scaled_neg hg hk hf
  · simp at h

/-- On integers, `s < t` gives `s ≤ t - 1` for a constant `t`. -/
def intTightUb : RuleFn
  | _, [.lt s (.int t)], [] => some (.le s (.int (t - 1)))
  | _, _, _ => none

theorem intTightUb_is_sound : Sound intTightUb := by
  open_rule intTightUb
  simp only [holds_lt, holds_le, eval_int, Value.asInt_ofInt] at hp ⊢
  omega

/-- On integers, `s > t` gives `s ≥ t + 1` for a constant `t`. -/
def intTightLb : RuleFn
  | _, [.gt s (.int t)], [] => some (.ge s (.int (t + 1)))
  | _, _, _ => none

theorem intTightLb_is_sound : Sound intTightLb := by
  open_rule intTightLb
  simp only [holds_gt, holds_ge, eval_int, Value.asInt_ofInt] at hp ⊢
  omega

end Checker
