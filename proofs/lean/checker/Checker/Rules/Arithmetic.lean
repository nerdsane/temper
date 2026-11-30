import Checker.Rules.Common

/-!
# Integer arithmetic

Named after cvc5's: `arith_poly_norm`, `arith_poly_norm_rel`, `arith_sum_ub`, `arith_mult_pos`,
`arith_mult_neg`, `arith_trichotomy`, `int_tight_ub` and `int_tight_lb`. Only `Int` is here: no `Real`. `normalForm` is the
polynomial normal form `arith.rs` computes: a sum of monomials, each a coefficient and its atoms, where
an atom is anything arithmetic does not look into.
-/

namespace Checker

/-! ## Polynomials -/

/-- A monomial: its atoms, in any order. -/
abbrev Monomial := List Term

/-- A sum of monomials, each with a coefficient. A monomial is here once, up to the order of its atoms,
and a coefficient may be zero. -/
abbrev Polynomial := List (Monomial × Int)

def addMonomial : Polynomial → Monomial → Int → Polynomial
  | [], a, k => [(a, k)]
  | (b, j) :: rest, a, k =>
      if a.isPerm b then (b, j + k) :: rest else (b, j) :: addMonomial rest a k

namespace Polynomial

def add (p q : Polynomial) : Polynomial :=
  q.foldl (fun acc t => addMonomial acc t.1 t.2) p

def scale (k : Int) (p : Polynomial) : Polynomial :=
  p.map fun t => (t.1, k * t.2)

/-- `acc + k·a·q` -/
def addProduct (acc : Polynomial) (a : Monomial) (k : Int) (q : Polynomial) : Polynomial :=
  q.foldl (fun acc t => addMonomial acc (a ++ t.1) (k * t.2)) acc

def mul (p q : Polynomial) : Polynomial :=
  p.foldl (fun acc t => addProduct acc t.1 t.2 q) []

def isZero (p : Polynomial) : Bool :=
  p.all (·.2 == 0)

end Polynomial

mutual
  /-- A term's polynomial normal form. Anything but arithmetic on integers is one atom. -/
  def normalForm : Term → Polynomial
    | .int n => [([], n)]
    | .app .add ts => sumForm ts
    | .app .mul ts => productForm ts
    | .app .sub ts => (differenceForm ts).getD [([.app .sub ts], 1)]
    | .app .neg ts => ((onlyForm ts).map (Polynomial.scale (-1))).getD [([.app .neg ts], 1)]
    | t => [([t], 1)]

  def sumForm : List Term → Polynomial
    | [] => []
    | t :: ts => (normalForm t).add (sumForm ts)

  def productForm : List Term → Polynomial
    | [] => [([], 1)]
    | t :: ts => (normalForm t).mul (productForm ts)

  /-- `a - b` for an argument list `[a, b]`. -/
  def differenceForm : List Term → Option Polynomial
    | [] => none
    | a :: rest => (onlyForm rest).map fun g => (normalForm a).add (g.scale (-1))

  /-- The form of the one term in a list of one. -/
  def onlyForm : List Term → Option Polynomial
    | [] => none
    | b :: rest =>
        match rest with
        | [] => some (normalForm b)
        | _ :: _ => none
end

section Meaning

variable {sig : Signature} (m : Model sig) (env : Env m)

noncomputable def monomialValue (a : Monomial) : Int :=
  a.foldr (fun t acc => (eval m t env).asInt * acc) 1

noncomputable def polynomialValue (p : Polynomial) : Int :=
  p.foldr (fun t acc => t.2 * monomialValue m env t.1 + acc) 0

variable {m env}

theorem monomialValue_perm {a b : Monomial} (h : a.Perm b) :
    monomialValue m env a = monomialValue m env b := by
  induction h with
  | nil => rfl
  | cons _ _ ih => simp only [monomialValue, List.foldr_cons] at ih ⊢; rw [ih]
  | swap _ _ _ => simp only [monomialValue, List.foldr_cons]; grind
  | trans _ _ ih₁ ih₂ => exact ih₁.trans ih₂

theorem monomialValue_append (a b : Monomial) :
    monomialValue m env (a ++ b) = monomialValue m env a * monomialValue m env b := by
  induction a with
  | nil => simp [monomialValue]
  | cons _ _ ih =>
      simp only [monomialValue, List.cons_append, List.foldr_cons] at ih ⊢
      rw [ih]; grind

theorem polynomialValue_addMonomial (a : Monomial) (k : Int) : ∀ p : Polynomial,
    polynomialValue m env (addMonomial p a k) =
      polynomialValue m env p + k * monomialValue m env a
  | [] => by simp [addMonomial, polynomialValue]
  | (b, j) :: rest => by
      simp only [addMonomial]
      split
      · rename_i hperm
        have hab := monomialValue_perm (m := m) (env := env) (List.isPerm_iff.1 hperm)
        simp only [polynomialValue, List.foldr_cons]
        rw [hab]; grind
      · have ih := polynomialValue_addMonomial a k rest
        simp only [polynomialValue, List.foldr_cons] at ih ⊢
        rw [ih]; grind

@[simp] theorem polynomialValue_add (p q : Polynomial) :
    polynomialValue m env (p.add q) = polynomialValue m env p + polynomialValue m env q := by
  simp only [Polynomial.add]
  induction q generalizing p with
  | nil => simp [polynomialValue]
  | cons t rest ih =>
      simp only [List.foldl_cons, ih, polynomialValue_addMonomial]
      simp only [polynomialValue, List.foldr_cons]
      grind

@[simp] theorem polynomialValue_scale (k : Int) (p : Polynomial) :
    polynomialValue m env (p.scale k) = k * polynomialValue m env p := by
  induction p with
  | nil => simp [Polynomial.scale, polynomialValue]
  | cons t rest ih =>
      simp only [Polynomial.scale, polynomialValue, List.map_cons, List.foldr_cons] at ih ⊢
      rw [ih]; grind

theorem polynomialValue_addProduct (a : Monomial) (k : Int) (q acc : Polynomial) :
    polynomialValue m env (acc.addProduct a k q) =
      polynomialValue m env acc + k * monomialValue m env a * polynomialValue m env q := by
  simp only [Polynomial.addProduct]
  induction q generalizing acc with
  | nil => simp [polynomialValue]
  | cons t rest ih =>
      simp only [List.foldl_cons, ih, polynomialValue_addMonomial, monomialValue_append]
      simp only [polynomialValue, List.foldr_cons]
      grind

theorem polynomialValue_mul (p q : Polynomial) :
    polynomialValue m env (p.mul q) = polynomialValue m env p * polynomialValue m env q := by
  have key : ∀ acc : Polynomial, polynomialValue m env
      (p.foldl (fun acc t => acc.addProduct t.1 t.2 q) acc) =
      polynomialValue m env acc + polynomialValue m env p * polynomialValue m env q := by
    induction p with
    | nil => intro acc; simp [polynomialValue]
    | cons t rest ih =>
        intro acc
        simp only [List.foldl_cons, ih, polynomialValue_addProduct]
        simp only [polynomialValue, List.foldr_cons]
        grind
  simpa [Polynomial.mul, polynomialValue] using key []

theorem isZero_value {p : Polynomial} (h : p.isZero = true) : polynomialValue m env p = 0 := by
  induction p with
  | nil => rfl
  | cons t rest ih =>
      simp only [Polynomial.isZero, List.all_cons, Bool.and_eq_true, beq_iff_eq] at h ih
      simp only [polynomialValue, List.foldr_cons] at ih ⊢
      rw [ih h.2, h.1]
      simp

mutual
  /-- A term's normal form has the term's value. -/
  theorem normalForm_value : ∀ t : Term, polynomialValue m env (normalForm t) = (eval m t env).asInt
    | .var _ | .bool _ | .quant _ _ _ | .witness _ _ => by
        simp [normalForm, polynomialValue, monomialValue]
    | .int n => by simp [normalForm, polynomialValue, monomialValue]
    | .app h ts => by
        cases h
        case add =>
          simp only [normalForm, eval_add, Value.asInt_ofInt]
          exact sumForm_value ts
        case mul =>
          simp only [normalForm, eval_mul, Value.asInt_ofInt]
          exact productForm_value ts
        case sub =>
          simp only [normalForm]
          cases hd : differenceForm ts with
          | none => simp [polynomialValue, monomialValue]
          | some f => simpa using differenceForm_value ts hd
        case neg =>
          simp only [normalForm]
          cases ho : onlyForm ts with
          | none => simp [polynomialValue, monomialValue]
          | some f =>
              obtain ⟨b, rfl, hb⟩ := onlyForm_value ts ho
              simp [hb]
        all_goals simp [normalForm, polynomialValue, monomialValue]

  theorem sumForm_value : ∀ ts : List Term,
      polynomialValue m env (sumForm ts) = Head.sumOf m (ts.map (eval m · env))
    | [] => by simp [sumForm, polynomialValue, Head.sumOf]
    | t :: ts => by
        have ih := sumForm_value ts
        simp only [Head.sumOf] at ih
        simp only [sumForm, polynomialValue_add, normalForm_value t, ih, Head.sumOf,
          List.map_cons, List.foldr_cons]

  theorem productForm_value : ∀ ts : List Term,
      polynomialValue m env (productForm ts) = Head.productOf m (ts.map (eval m · env))
    | [] => by simp [productForm, polynomialValue, monomialValue, Head.productOf]
    | t :: ts => by
        have ih := productForm_value ts
        simp only [Head.productOf] at ih
        simp only [productForm, polynomialValue_mul, normalForm_value t, ih, Head.productOf,
          List.map_cons, List.foldr_cons]

  theorem differenceForm_value : ∀ (ts : List Term) {f : Polynomial},
      differenceForm ts = some f → polynomialValue m env f = (eval m (.app .sub ts) env).asInt
    | [], f, h => by simp [differenceForm] at h
    | a :: rest, f, h => by
        simp only [differenceForm, Option.map_eq_some_iff] at h
        obtain ⟨g, hg, rfl⟩ := h
        obtain ⟨b, rfl, hb⟩ := onlyForm_value rest hg
        simp only [polynomialValue_add, polynomialValue_scale, normalForm_value a, hb, eval_sub,
          Value.asInt_ofInt]
        omega

  theorem onlyForm_value : ∀ (ts : List Term) {f : Polynomial}, onlyForm ts = some f →
      ∃ b, ts = [b] ∧ polynomialValue m env f = (eval m b env).asInt
    | [], f, h => by simp [onlyForm] at h
    | b :: rest, f, h => by
        cases rest with
        | nil =>
            simp only [onlyForm, Option.some.injEq] at h; subst h
            exact ⟨b, rfl, normalForm_value b⟩
        | cons _ _ => simp [onlyForm] at h
end

end Meaning

/-- `a = b` when both sides have one normal form. -/
def arithPolyNorm : RuleFn
  | sig, _, [.eq a b] =>
      if sortOf sig a = some .int ∧ sortOf sig b = some .int ∧
          ((normalForm a).add ((normalForm b).scale (-1))).isZero
      then some (.eq a b) else none
  | _, _, _ => none

theorem arithPolyNorm_is_sound : Sound arithPolyNorm := by
  open_rule arithPolyNorm
  split at h
  · simp only [Option.some.injEq] at h; subst h
    rename_i a b hc'
    obtain ⟨ha, hb, hz⟩ := hc'
    have hv := isZero_value (m := m) (env := env) hz
    simp only [polynomialValue_add, polynomialValue_scale, normalForm_value] at hv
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

/-- A non-zero literal and the difference it scales, read from `(* c (- x y))` or `(* c (- x y) 1)`. -/
def scaledDifference : Term → Option (Int × Term × Term)
  | .app .mul [.int c, .app .sub [x, y]] => if c ≠ 0 then some (c, x, y) else none
  | .app .mul [.int c, .app .sub [x, y], .int 1] => if c ≠ 0 then some (c, x, y) else none
  | _ => none

theorem scaledDifference_value {sig : Signature} {m : Model sig} {env : Env m} {t x y : Term} {c : Int}
    (h : scaledDifference t = some (c, x, y)) :
    (eval m t env).asInt = c * ((eval m x env).asInt - (eval m y env).asInt) := by
  unfold scaledDifference at h
  split at h
  · split at h
    · simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl, rfl⟩ := h
      simp [Head.productOf]
    · simp at h
  · split at h
    · simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl, rfl⟩ := h
      simp [Head.productOf]
    · simp at h
  · simp at h

/-- `cx·(x₁ - x₂) = cy·(y₁ - y₂)` gives `(x₁ ⋈ x₂) = (y₁ ⋈ y₂)`, for a relation `⋈` the constants
keep. -/
def arithPolyNormRel : RuleFn
  | sig, [.eq l r], [.eq (.app op [x₁', x₂']) (.app op' [y₁', y₂'])] =>
      match scaledDifference l, scaledDifference r with
      | some (cx, x₁, x₂), some (cy, y₁, y₂) =>
          if x₁' = x₁ ∧ x₂' = x₂ ∧ y₁' = y₁ ∧ y₂' = y₂ ∧ op' = op ∧ relationKeptBy op cx cy ∧
              sortOf sig x₁ = some .int ∧ sortOf sig x₂ = some .int ∧
              sortOf sig y₁ = some .int ∧ sortOf sig y₂ = some .int
          then some (.eq (.app op [x₁, x₂]) (.app op [y₁, y₂])) else none
      | _, _ => none
  | _, _, _ => none

theorem arithPolyNormRel_is_sound : Sound arithPolyNormRel := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold arithPolyNormRel at h
  split at h
  · rename_i l r r₁ x₁' x₂' r₂ y₁' y₂'
    split at h
    · rename_i cx x₁ x₂ cy y₁ y₂ hl hr
      split at h
      · simp only [Option.some.injEq] at h; subst h
        rename_i hcond
        obtain ⟨rfl, rfl, rfl, rfl, rfl, hkept, hx1, hx2, hy1, hy2⟩ := hcond
        simp only [List.mem_singleton, forall_eq, holds_eq] at hp
        have hp' : cx * ((eval m x₁' env).asInt - (eval m x₂' env).asInt) =
            cy * ((eval m y₁' env).asInt - (eval m y₂' env).asInt) := by
          rw [← scaledDifference_value hl, ← scaledDifference_value hr, hp]
        generalize hu : (eval m x₁' env).asInt - (eval m x₂' env).asInt = u at hp'
        generalize hv : (eval m y₁' env).asInt - (eval m y₂' env).asInt = v at hp'
        simp only [holds_eq]
        cases r₂ <;> simp only [relationKeptBy, Bool.false_eq_true] at hkept
        case eq =>
          simp only [bne_iff_ne, Bool.and_eq_true] at hkept
          have hzero := scaled_nonzero_zero hp' hkept.1 hkept.2
          rw [eval_eq, eval_eq, eval_int_of_sort m hEnv hx1, eval_int_of_sort m hEnv hx2,
            eval_int_of_sort m hEnv hy1, eval_int_of_sort m hEnv hy2]
          have : (eval m x₁' env).asInt = (eval m x₂' env).asInt ↔
              (eval m y₁' env).asInt = (eval m y₂' env).asInt := by omega
          simp [this]
        all_goals
          have hsign : (cx > 0 ∧ cy > 0) ∨ (cx < 0 ∧ cy < 0) := by
            simp only [Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq] at hkept
            exact hkept
          obtain ⟨hneg, hzero⟩ := sign_of_scaled_equal hp' hsign
          simp only [eval_lt, eval_le, eval_gt, eval_ge, Value.bool.injEq, decide_eq_decide]
          omega
      · simp at h
    · simp at h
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
  | _, ps, _ =>
      (sumOfBounds ps).map fun r =>
        if r.1 then .lt (.add r.2.1) (.add r.2.2) else .le (.add r.2.1) (.add r.2.2)

theorem arithSumUb_is_sound : Sound arithSumUb := by
  intro sig premises args c h hs hc m env hEnv hp
  simp only [arithSumUb, Option.map_eq_some_iff] at h
  obtain ⟨⟨strict, as, bs⟩, hsum, rfl⟩ := h
  obtain ⟨hle, hlt⟩ := sumOfBounds_value _ hsum hp
  cases strict
  · simpa using hle
  · simpa using hlt rfl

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
  | _, _, [k, f] =>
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
  | _, _, [k, f] =>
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
  | _, [.lt s (.int t)], _ => some (.le s (.int (t - 1)))
  | _, _, _ => none

theorem intTightUb_is_sound : Sound intTightUb := by
  open_rule intTightUb
  simp only [holds_lt, holds_le, eval_int, Value.asInt_ofInt] at hp ⊢
  omega

/-- On integers, `s > t` gives `s ≥ t + 1` for a constant `t`. -/
def intTightLb : RuleFn
  | _, [.gt s (.int t)], _ => some (.ge s (.int (t + 1)))
  | _, _, _ => none

theorem intTightLb_is_sound : Sound intTightLb := by
  open_rule intTightLb
  simp only [holds_gt, holds_ge, eval_int, Value.asInt_ofInt] at hp ⊢
  omega

/-! ## Trichotomy -/

/-- The relation a literal says does not hold of two terms: `(>= a b)` says `(< a b)` doesn't. -/
def relationDenied : Term → Option (Head × Term × Term)
  | .not (.eq a b) => some (.eq, a, b)
  | .not (.lt a b) => some (.lt, a, b)
  | .not (.gt a b) => some (.gt, a, b)
  | .ge a b => some (.lt, a, b)
  | .le a b => some (.gt, a, b)
  | _ => none

/-- The one of `=`, `<` and `>` that is neither of two others, given in that order. -/
def thirdRelation : Head → Head → Option Head
  | .eq, .lt => some .gt
  | .eq, .gt => some .lt
  | .lt, .gt => some .eq
  | _, _ => none

/-- This is cvc5's `arith_trichotomy` on integers: two literals denying two of `=`, `<` and `>` of the same
terms, in that order, give the third. cvc5 writes them in either order, and the other is refused: taking both
would take a proof with the two swapped, which the proof check's mutants say is broken. -/
def arithTrichotomy : RuleFn
  | _, [f, g], _ =>
      match relationDenied f, relationDenied g with
      | some (r, a, b), some (s, c, d) =>
          if a = c ∧ b = d then (thirdRelation r s).map fun t => .app t [a, b] else none
      | _, _ => none
  | _, _, _ => none

section Trichotomy

variable {sig : Signature} {m : Model sig} {env : Env m}

theorem not_holds_of_relationDenied {f a b : Term} {r : Head} (h : relationDenied f = some (r, a, b))
    (hf : Holds m env f) : ¬ Holds m env (.app r [a, b]) := by
  unfold relationDenied at h
  split at h <;> simp only [Option.some.injEq, Prod.mk.injEq, reduceCtorEq] at h
  all_goals obtain ⟨rfl, rfl, rfl⟩ := h
  · simpa using hf
  · simpa using hf
  · simpa using hf
  · simp only [holds_ge] at hf; simp only [holds_lt]; omega
  · simp only [holds_le] at hf; simp only [holds_gt]; omega

theorem sortOf_compare_inv {h : Head} (hh : h = .lt ∨ h = .gt ∨ h = .ge ∨ h = .le) {a b : Term}
    (hs : sortOf sig (.app h [a, b]) = some .bool) : sortOf sig a = some .int ∧ sortOf sig b = some .int := by
  cases ha : sortOf sig a with
  | none => rcases hh with rfl | rfl | rfl | rfl <;> simp [sortOf_app, sortsOf_cons, ha] at hs
  | some s =>
    cases hb : sortOf sig b with
    | none => rcases hh with rfl | rfl | rfl | rfl <;> simp [sortOf_app, sortsOf_cons, sortsOf_nil, ha, hb] at hs
    | some u =>
      rcases hh with rfl | rfl | rfl | rfl <;>
        (simp only [sortOf_app, sortsOf_cons, sortsOf_nil, ha, hb, Option.bind_some, Head.resultSort] at hs
         split at hs <;> simp_all)

theorem sortOf_not_inv {x : Term} (h : sortOf sig (.not x) = some .bool) : sortOf sig x = some .bool := by
  cases hx : sortOf sig x with
  | none => simp [sortOf_app, sortsOf_cons, hx] at h
  | some t =>
    simp only [sortOf_app, sortsOf_cons, sortsOf_nil, hx, Option.bind_some, Head.resultSort] at h
    cases t <;> simp_all

/-- A literal denying any but `=` is over integers. -/
theorem sortOf_of_relationDenied {f a b : Term} {r : Head} (h : relationDenied f = some (r, a, b))
    (hr : r ≠ .eq) (hs : sortOf sig f = some .bool) : sortOf sig a = some .int ∧ sortOf sig b = some .int := by
  unfold relationDenied at h
  split at h <;> simp only [Option.some.injEq, Prod.mk.injEq, reduceCtorEq] at h
  all_goals obtain ⟨rfl, rfl, rfl⟩ := h
  · exact (hr rfl).elim
  all_goals first
    | exact sortOf_compare_inv (by simp) hs
    | exact sortOf_compare_inv (by simp) (sortOf_not_inv hs)

theorem arithTrichotomy_is_sound : Sound arithTrichotomy := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold arithTrichotomy at h
  split at h
  · rename_i f g
    simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq] at hp hs
    split at h
    · rename_i r a b s c' d hf hg
      split at h
      · rename_i hsame
        obtain ⟨rfl, rfl⟩ := hsame
        simp only [Option.map_eq_some_iff] at h
        obtain ⟨t, ht, rfl⟩ := h
        have h1 := not_holds_of_relationDenied (m := m) (env := env) hf hp.1
        have h2 := not_holds_of_relationDenied (m := m) (env := env) hg hp.2
        have ints : sortOf sig a = some .int ∧ sortOf sig b = some .int := by
          by_cases hr : r = .eq
          · have hs' : s ≠ .eq := by
              rintro rfl; subst hr; simp [thirdRelation] at ht
            exact sortOf_of_relationDenied hg hs' hs.2
          · exact sortOf_of_relationDenied hf hr hs.1
        have heq : eval m a env = eval m b env ↔ (eval m a env).asInt = (eval m b env).asInt :=
          ⟨fun he => by rw [he], fun he => by
            rw [eval_int_of_sort m hEnv ints.1, eval_int_of_sort m hEnv ints.2, he]⟩
        cases r <;> cases s <;> simp [thirdRelation] at ht <;> subst ht <;>
          simp only [holds_eq, holds_lt, holds_gt, heq] at h1 h2 ⊢ <;> omega
      · simp at h
    · simp at h
  · simp at h

end Trichotomy

/-- `c·x ≥ k` over integers, for a literal `c`, is `x ≥ n`, for the least `n` whose multiple by `c` reaches `k`, which
says `c` is positive. cvc5's `arith-int-geq-tighten` says this through a real number, and this says it of integers alone. -/
def intGeqScaled : RuleFn
  | sig, _, [.eq (.ge (.mul [.int c, x]) (.int k)) (.ge x' (.int n))] =>
      if x' = x ∧ k ≤ c * n ∧ c * (n - 1) < k ∧ sortOf sig x = some .int then
        some (.eq (.ge (.mul [.int c, x]) (.int k)) (.ge x' (.int n)))
      else none
  | _, _, _ => none

theorem intGeqScaled_is_sound : Sound intGeqScaled := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold intGeqScaled at h
  split at h
  · rename_i cc x k x' n
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hcond
      obtain ⟨rfl, hreach, hbelow, _⟩ := hcond
      have hpos : 0 < cc := by
        have hsplit := Int.mul_sub cc n 1
        rw [Int.mul_one] at hsplit
        omega
      simp only [holds_eq, eval_ge, Value.bool.injEq, decide_eq_decide, productOf_two, eval_int, Value.asInt_ofInt]
      generalize (eval m x' env).asInt = v
      constructor
      · intro hv
        refine Int.not_lt.1 fun hlt => ?_
        have hle : v ≤ n - 1 := by omega
        have hmul := Int.mul_le_mul_of_nonneg_left hle (Int.le_of_lt hpos)
        omega
      · intro hv
        have hmul := Int.mul_le_mul_of_nonneg_left hv (Int.le_of_lt hpos)
        omega
    · simp at h
  · simp at h

/-- `c·x = k` over integers is false, for a literal `c` and a `k` strictly between two multiples of `c` in a row, the
lesser being `c·n` for the `n` a proof gives, which says `c` is positive. cvc5's `arith-int-eq-conflict` says this through a real number. -/
def intEqScaled : RuleFn
  | sig, _, [.eq (.eq (.mul [.int c, x]) (.int k)) (.bool false), .int n] =>
      if c * n < k ∧ k < c * (n + 1) ∧ sortOf sig x = some .int then
        some (.eq (.eq (.mul [.int c, x]) (.int k)) (.bool false))
      else none
  | _, _, _ => none

theorem intEqScaled_is_sound : Sound intEqScaled := by
  intro sig premises args c h hs hc m env hEnv hp
  unfold intEqScaled at h
  split at h
  · rename_i cc x k n
    split at h
    · simp only [Option.some.injEq] at h; subst h
      rename_i hcond
      obtain ⟨hlow, hhigh, _⟩ := hcond
      have hpos : 0 < cc := by
        have hsplit := Int.mul_add cc n 1
        rw [Int.mul_one] at hsplit
        omega
      simp only [holds_eq, eval_eq, eval_bool, eval_int]
      congr 1
      simp only [decide_eq_false_iff_not]
      intro hv
      have hprod := productOf_two (m := m) (env := env) (.int cc) x
      rw [hv] at hprod
      simp only [eval_int, Value.asInt_ofInt] at hprod
      generalize (eval m x env).asInt = v at hprod
      by_cases hle : v ≤ n
      · have hmul := Int.mul_le_mul_of_nonneg_left hle (Int.le_of_lt hpos)
        omega
      · have hge : n + 1 ≤ v := by omega
        have hmul := Int.mul_le_mul_of_nonneg_left hge (Int.le_of_lt hpos)
        omega
    · simp at h
  · simp at h

end Checker
