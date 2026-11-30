import Checker.Meaning

/-!
# Sort checking

`sortOf` is the checker's sort check, and says what the Rust terms' constructors say: a term that is
ill-sorted here can't exist there. `eval_sorted` says it is right: a term the check gives sort `s`
evaluates to a value of sort `s`. The checker refuses any formula that is not Bool-sorted, and a rule
that needs a side's value to be of the right kind reads it off this check.
-/

namespace Checker

open Classical

namespace Head

/-- The sort of an application, from the sorts of its arguments. `and`, `or`, `+` and `*` take at
least one argument and `distinct` at least two. -/
def resultSort (sig : Signature) : Head → List Ty → Option Ty
  | .not, [.bool] => some .bool
  | .and, t :: tys | .or, t :: tys => if (t :: tys).all (· == .bool) then some .bool else none
  | .implies, [.bool, .bool] | .xor, [.bool, .bool] => some .bool
  | .eq, [a, b] => if a = b then some .bool else none
  | .distinct, a :: b :: tys => if (b :: tys).all (· == a) then some .bool else none
  | .purify, [a] => some a
  | .ite, [.bool, a, b] => if a = b then some a else none
  | .add, t :: tys | .mul, t :: tys => if (t :: tys).all (· == .int) then some .int else none
  | .sub, [.int, .int] => some .int
  | .neg, [.int] => some .int
  | .lt, [.int, .int] | .le, [.int, .int] | .gt, [.int, .int] | .ge, [.int, .int] => some .bool
  | .select, [.map k v, i] => if sig.isKey k ∧ i = k then some v else none
  | .store, [.map k v, i, e] => if sig.isKey k ∧ i = k ∧ e = v then some (.map k v) else none
  | .symbol f, tys =>
      match sig.symbolOf f with
      | some (params, r) => if params = tys then some r else none
      | none => none
  | .ctor d c, tys => if sig.fieldsOf d c = some tys then some (.data d) else none
  | .isCtor d c, [.data d'] => if d' = d ∧ (sig.fieldsOf d c).isSome then some .bool else none
  | .field d c i, [.data d'] =>
      match (sig.fieldsOf d c).bind (·[i]?) with
      | some t => if d' = d ∧ sig.declared t then some t else none
      | none => none
  | _, _ => none

end Head

/-- No variable twice. -/
def distinctVars : List Var → Bool
  | [] => true
  | v :: vs => !vs.contains v && distinctVars vs

/-- What a quantifier may bind: at least one variable, each once, each of a declared sort. -/
def bindsWell (sig : Signature) (vs : List Var) : Bool :=
  !vs.isEmpty && distinctVars vs && vs.all (sig.declared ·.ty)

mutual
  /-- The sort of a term, or `none` if it is ill-sorted. -/
  def sortOf (sig : Signature) : Term → Option Ty
    | .var v => if sig.declared v.ty then some v.ty else none
    | .bool _ => some .bool
    | .int _ => some .int
    | .app h args => (sortsOf sig args).bind (Head.resultSort sig h)
    | .quant _ vs body => if bindsWell sig vs ∧ sortOf sig body = some .bool then some .bool else none
    | .witness (.quant .forall_ vs body) i =>
        if bindsWell sig vs ∧ sortOf sig body = some .bool ∧
            (Term.freeVars (.quant .forall_ vs body)).isEmpty then
          vs[i]?.map (·.ty)
        else none
    | .witness _ _ => none

  def sortsOf (sig : Signature) : List Term → Option (List Ty)
    | [] => some []
    | t :: ts =>
        match sortOf sig t, sortsOf sig ts with
        | some s, some ss => some (s :: ss)
        | _, _ => none
end

section Soundness

variable {sig : Signature}

theorem sortOf_var (v : Var) : sortOf sig (.var v) =
    if sig.declared v.ty then some v.ty else none := by simp [sortOf]
theorem sortOf_app (h : Head) (args : List Term) :
    sortOf sig (.app h args) = (sortsOf sig args).bind (Head.resultSort sig h) := by simp [sortOf]
theorem sortOf_quant (q : Quantifier) (vs : List Var) (body : Term) :
    sortOf sig (.quant q vs body) =
      if bindsWell sig vs ∧ sortOf sig body = some .bool then some .bool else none := by
  simp [sortOf]
theorem sortsOf_nil : sortsOf sig [] = some [] := by simp [sortsOf]
theorem sortsOf_cons (t : Term) (ts : List Term) : sortsOf sig (t :: ts) =
    match sortOf sig t, sortsOf sig ts with
    | some s, some ss => some (s :: ss)
    | _, _ => none := by simp [sortsOf]

/-! ## Keys -/

theorem mem_ctors_of_fields {d c : Name} {tys : List Ty}
    (h : sig.fieldsOf d c = some tys) : (c, tys) ∈ sig.ctorsOf d := by
  simp only [Signature.fieldsOf] at h
  generalize sig.ctorsOf d = l at h
  induction l with
  | nil => simp at h
  | cons p rest ih =>
      simp only [List.lookup] at h
      split at h
      · rename_i he
        simp only [beq_iff_eq] at he
        simp only [Option.some.injEq] at h
        subst h; subst he
        simp
      · simp [ih h]

/-- A datatype that can key a map has only fields that can. -/
theorem isKey_of_field {d c : Name} {tys : List Ty} (hd : sig.isKey (.data d) = true)
    (hf : sig.fieldsOf d c = some tys) : ∀ t ∈ tys, sig.isKey t = true := by
  intro t ht
  simp only [Signature.isKey, List.contains_iff_mem] at hd
  by_cases hsettled : sig.stillNoMap sig.keySearch = sig.keySearch
  · have hkeys : sig.keyDatatypes = sig.keySearch := by simp [Signature.keyDatatypes, hsettled]
    rw [hkeys, ← hsettled] at hd
    simp only [Signature.stillNoMap, List.mem_filter, List.all_eq_true] at hd
    have := hd.2 _ (mem_ctors_of_fields hf) t ht
    cases t with
    | map _ _ => simp [Signature.noMapGiven] at this
    | data e =>
        simp only [Signature.noMapGiven, List.contains_iff_mem] at this
        simp only [Signature.isKey, List.contains_iff_mem, hkeys]
        exact this
    | _ => rfl
  · simp [Signature.keyDatatypes, hsettled] at hd

variable {C : Name → Type} {A : Arrays C}

mutual
  /-- A key is a value of its sort. -/
  theorem KeyHasSort.toValue {k : Key C} {t : Ty} : KeyHasSort sig k t → HasSort sig A k.toValue t
    | .bool b => .bool b
    | .int n => .int n
    | .elem s x hs => .elem s x hs
    | .data hf hs => .data hf (KeysHaveSorts.toValues hs)

  theorem KeysHaveSorts.toValues {ks : List (Key C)} {ts : List Ty} :
      KeysHaveSorts sig ks ts → AllHaveSorts sig A (Key.toValues ks) ts
    | .nil => .nil
    | .cons h hs => .cons (KeyHasSort.toValue h) (KeysHaveSorts.toValues hs)
end

mutual
  /-- A value of a sort that can key a map is a key of that sort. -/
  theorem HasSort.key_of {v : Value C} {t : Ty} : HasSort sig A v t → sig.isKey t = true →
      ∃ k, v = k.toValue ∧ KeyHasSort sig k t
    | .bool b, _ => ⟨.bool b, rfl, .bool b⟩
    | .int n, _ => ⟨.int n, rfl, .int n⟩
    | .elem s x hs, _ => ⟨.elem s x, rfl, .elem s x hs⟩
    | .data hf hs, ht => by
        obtain ⟨ks, rfl, hks⟩ := AllHaveSorts.keys_of hs (isKey_of_field ht hf)
        exact ⟨.data _ ks, by simp [Key.toValue], .data hf hks⟩
    | .map _ _ _, ht => by simp [Signature.isKey] at ht

  theorem AllHaveSorts.keys_of {vs : List (Value C)} {ts : List Ty} :
      AllHaveSorts sig A vs ts → (∀ t ∈ ts, sig.isKey t = true) →
      ∃ ks, vs = Key.toValues ks ∧ KeysHaveSorts sig ks ts
    | .nil, _ => ⟨[], rfl, .nil⟩
    | .cons h hs, ht => by
        simp only [List.mem_cons, forall_eq_or_imp] at ht
        obtain ⟨k, rfl, hk⟩ := HasSort.key_of h ht.1
        obtain ⟨ks, rfl, hks⟩ := AllHaveSorts.keys_of hs ht.2
        exact ⟨k :: ks, by simp [Key.toValues], .cons hk hks⟩
end

theorem HasSort.bool_of {v : Value C} (h : HasSort sig A v .bool) : ∃ b, v = .ofBool b := by
  cases h with
  | bool b => exact ⟨b, rfl⟩

theorem HasSort.int_of {v : Value C} (h : HasSort sig A v .int) : ∃ n, v = .ofInt n := by
  cases h with
  | int n => exact ⟨n, rfl⟩

theorem AllHaveSorts.getElem {vs : List (Value C)} {tys : List Ty}
    (h : AllHaveSorts sig A vs tys) {i : Nat} {t : Ty} (hi : tys[i]? = some t) :
    ∃ s, vs[i]? = some s ∧ HasSort sig A s t := by
  induction tys generalizing vs i with
  | nil => simp at hi
  | cons _ _ ih =>
      cases h with
      | cons hs hrest =>
          cases i with
          | zero => simp at hi; subst hi; exact ⟨_, by simp, hs⟩
          | succ i => simpa using ih hrest (by simpa using hi)

theorem AllHaveSorts.length_eq {vs : List (Value C)} {tys : List Ty}
    (h : AllHaveSorts sig A vs tys) : vs.length = tys.length := by
  induction tys generalizing vs with
  | nil => cases h; rfl
  | cons _ _ ih =>
      cases h with
      | cons _ hrest => simp [ih hrest]

/-- Each head turns arguments of the right sorts into a value of its result sort. -/
theorem meaning_sorted (m : Model sig) {h : Head} {vs : List (Value m.carrier)}
    {tys : List Ty} {s : Ty} (hr : Head.resultSort sig h tys = some s)
    (hv : m.AllSorted vs tys) : m.Sorted (Head.meaning m h vs) s := by
  have sb (b : Bool) : m.Sorted (Value.ofBool b) .bool := .bool b
  have si (n : Int) : m.Sorted (Value.ofInt n) .int := .int n
  cases h with
  | list => simp [Head.resultSort] at hr
  | symbol f =>
      simp only [Head.resultSort] at hr
      split at hr
      · rename_i params r hsym
        split at hr
        · simp only [Option.some.injEq] at hr; subst hr
          rename_i he; subst he
          exact m.interp_sorted f _ _ vs hsym hv
        · simp at hr
      · simp at hr
  | and | or =>
      cases tys with
      | nil => simp [Head.resultSort] at hr
      | cons _ _ =>
          simp only [Head.resultSort] at hr
          split at hr <;> simp at hr
          subst hr; simp only [Head.meaning]; exact sb _
  | add | mul =>
      cases tys with
      | nil => simp [Head.resultSort] at hr
      | cons _ _ =>
          simp only [Head.resultSort] at hr
          split at hr <;> simp at hr
          subst hr; simp only [Head.meaning]; exact si _
  | ctor d c =>
      simp only [Head.resultSort] at hr
      split at hr
      · rename_i hc
        simp only [Option.some.injEq] at hr; subst hr
        exact .data hc hv
      · simp at hr
  | not =>
      cases hv with
      | nil => simp [Head.resultSort] at hr
      | cons h1 hrest =>
        cases hrest with
        | cons _ _ => simp [Head.resultSort] at hr
        | nil =>
          rename_i t
          cases t <;> simp [Head.resultSort] at hr
          subst hr; simp only [Head.meaning]; exact sb _
  | distinct =>
      match vs, tys, hv with
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ =>
          simp only [Head.resultSort] at hr
          split at hr <;> simp at hr
          subst hr; simp only [Head.meaning]; exact sb _
  | purify =>
      match vs, tys, hv with
      | [a], [ta], .cons ha .nil =>
          simp only [Head.resultSort, Option.some.injEq] at hr
          subst hr; simp only [Head.meaning]; exact ha
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | implies | xor | sub | lt | le | gt | ge =>
      match vs, tys, hv with
      | [a, b], [ta, tb], _ =>
          cases ta <;> cases tb <;> simp [Head.resultSort] at hr <;> subst hr <;>
            simp only [Head.meaning] <;> first | exact sb _ | exact si _
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _, _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | neg =>
      match vs, tys, hv with
      | [a], [ta], _ =>
          cases ta <;> simp [Head.resultSort] at hr
          subst hr; simp only [Head.meaning]; exact si _
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | eq =>
      match vs, tys, hv with
      | [a, b], [ta, tb], _ =>
          simp [Head.resultSort] at hr
          obtain ⟨_, rfl⟩ := hr
          simp only [Head.meaning]; exact sb _
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _, _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | ite =>
      match vs, tys, hv with
      | [c, a, b], [tc, ta, tb], .cons _ (.cons ha (.cons hb .nil)) =>
          cases tc <;> simp [Head.resultSort] at hr
          obtain ⟨rfl, rfl⟩ := hr
          simp only [Head.meaning]
          split <;> assumption
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | [_, _], _, .cons _ (.cons _ .nil) => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _ :: _, _ :: _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | select =>
      match vs, tys, hv with
      | [a, i], [ta, ti], .cons ha (.cons hi .nil) =>
          cases ta <;> simp [Head.resultSort] at hr
          obtain ⟨⟨hk, rfl⟩, rfl⟩ := hr
          simp only [Head.meaning]
          cases ha with
          | map _ he _ =>
              obtain ⟨k, rfl, hks⟩ := hi.key_of hk
              simp only [Key.asKey_toValue, Value.read_map]
              exact he _ hks
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _, _ :: _ :: _ :: _, _ =>
          simp [Head.resultSort] at hr
  | store =>
      match vs, tys, hv with
      | [a, i, e], [ta, ti, te], .cons ha (.cons hi (.cons he .nil)) =>
          cases ta <;> simp [Head.resultSort] at hr
          obtain ⟨⟨hk, rfl, rfl⟩, rfl⟩ := hr
          simp only [Head.meaning]
          cases ha with
          | map harr hentries hrest =>
              obtain ⟨k, rfl, hks⟩ := hi.key_of hk
              have hkey : k.toValue.asKey = k := Key.asKey_toValue k
              simp only [hkey, Value.read_map]
              refine .map (m.store_is_array _ _ _ _ _ harr hks he) (fun x hx => ?_) (fun x hx => ?_)
              · split
                · exact he
                · exact hentries x hx
              · have hne : x ≠ k := fun hxk => hx (hxk ▸ hks)
                simpa [hne] using hrest x hx
      | [], _, .nil => simp [Head.resultSort] at hr
      | [_], _, .cons _ .nil => simp [Head.resultSort] at hr
      | [_, _], _, .cons _ (.cons _ .nil) => simp [Head.resultSort] at hr
      | _ :: _ :: _ :: _ :: _, _ :: _ :: _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | isCtor d c =>
      match vs, tys, hv with
      | [a], [ta], .cons ha .nil =>
          cases ta <;> simp [Head.resultSort] at hr
          obtain ⟨_, rfl⟩ := hr
          cases ha
          simp only [Head.meaning]; exact sb _
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr
  | field d c i =>
      match vs, tys, hv with
      | [a], [ta], .cons ha .nil =>
          cases ta <;> simp [Head.resultSort] at hr
          rename_i d'
          split at hr
          · rename_i t hfield
            simp at hr
            obtain ⟨⟨rfl, hdecl⟩, rfl⟩ := hr
            cases ha with
            | @data _ k fs ctys hk hfields =>
                simp only [Head.meaning]
                by_cases hkc : k = c
                · subst hkc
                  simp only [Option.bind_eq_some_iff] at hfield
                  obtain ⟨ftys, hf, hi⟩ := hfield
                  rw [hk] at hf; simp only [Option.some.injEq] at hf; subst hf
                  obtain ⟨sf, hsf, hsort⟩ := hfields.getElem hi
                  simpa [hsf] using hsort
                · simp only [hkc, ite_false]
                  exact m.wrongField_sorted _ _ _ _ _ (.data hk hfields) hfield hdecl
          · simp at hr
      | [], _, .nil => simp [Head.resultSort] at hr
      | _ :: _ :: _, _ :: _ :: _, _ => simp [Head.resultSort] at hr

/-- A witness is a value of its variable's sort. -/
theorem witnessMeaning_sorted (m : Model sig) {vs : List Var}
    (f : List (Value m.carrier) → Value m.carrier) {i : Nat} {t : Ty}
    (hi : vs[i]?.map (·.ty) = some t) (hdecl : sig.declared t = true) :
    m.Sorted (witnessMeaning m vs f i) t := by
  have hother : (vs[i]?.map (·.ty)).getD .bool = t := by rw [hi]; rfl
  simp only [witnessMeaning, hother]
  split
  · rename_i h
    have hspec := (Classical.choose_spec h).1
    have hi' : (vs.map (·.ty))[i]? = some t := by simpa using hi
    obtain ⟨s, hs, hsort⟩ := hspec.getElem hi'
    simpa [hs] using hsort
  · exact m.someValue_sorted _ hdecl

theorem declared_of_bindsWell {vs : List Var} (h : bindsWell sig vs = true) {i : Nat} {t : Ty}
    (hi : vs[i]?.map (·.ty) = some t) : sig.declared t = true := by
  simp only [bindsWell, Bool.and_eq_true, List.all_eq_true] at h
  simp only [Option.map_eq_some_iff] at hi
  obtain ⟨v, hv, rfl⟩ := hi
  exact h.2 v (List.mem_of_getElem? hv)

mutual
  /-- The sort check is right: a term of sort `s` evaluates to a value of sort `s`. -/
  theorem eval_sorted (m : Model sig) {env : Env m} (hEnv : env.Sorted) :
      ∀ (t : Term) {s : Ty}, sortOf sig t = some s → m.Sorted (eval m t env) s
    | .var v, s, h => by
        simp only [sortOf] at h
        split at h
        · simp only [Option.some.injEq] at h; subst h
          simpa using hEnv v ‹_›
        · simp at h
    | .bool _, s, h => by
        simp only [sortOf, Option.some.injEq] at h; subst h; exact .bool _
    | .int _, s, h => by
        simp only [sortOf, Option.some.injEq] at h; subst h; exact .int _
    | .app h args, s, hs => by
        simp only [sortOf, Option.bind_eq_some_iff] at hs
        obtain ⟨tys, hargs, hr⟩ := hs
        simp only [eval]
        exact meaning_sorted m hr (evalList_sorted m hEnv args hargs)
    | .quant q vs body, s, hs => by
        simp only [sortOf] at hs
        split at hs
        · simp only [Option.some.injEq] at hs; subst hs
          simp only [eval]
          cases q <;> simp only [quantMeaning] <;> exact .bool _
        · simp at hs
    | .witness (.quant .forall_ vs body) i, s, hs => by
        simp only [sortOf] at hs
        split at hs
        · rename_i hc
          simp only [eval]
          exact witnessMeaning_sorted m _ hs (declared_of_bindsWell hc.1 hs)
        · simp at hs
    | .witness (.quant .exists_ _ _) _, s, hs | .witness (.var _) _, s, hs | .witness (.bool _) _, s, hs
    | .witness (.int _) _, s, hs | .witness (.app _ _) _, s, hs | .witness (.witness _ _) _, s, hs => by
        simp [sortOf] at hs

  theorem evalList_sorted (m : Model sig) {env : Env m} (hEnv : env.Sorted) :
      ∀ (ts : List Term) {ss : List Ty}, sortsOf sig ts = some ss →
        m.AllSorted (evalList m ts env) ss
    | [], ss, h => by
        simp only [sortsOf, Option.some.injEq] at h; subst h; exact .nil
    | t :: ts, ss, h => by
        simp only [sortsOf] at h
        split at h
        · rename_i s' ss' h1 h2
          simp only [Option.some.injEq] at h; subst h
          exact .cons (eval_sorted m hEnv t h1) (evalList_sorted m hEnv ts h2)
        · simp at h
end

/-- A term of sort Bool evaluates to a Boolean. -/
theorem eval_bool_of_sort (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (h : sortOf sig t = some .bool) : eval m t env = .ofBool (eval m t env).asBool := by
  obtain ⟨b, hb⟩ := (eval_sorted m hEnv t h).bool_of
  simp [hb]

theorem eval_true_of_holds (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (hs : sortOf sig t = some .bool) (h : Holds m env t) : eval m t env = .ofBool true := by
  rw [eval_bool_of_sort m hEnv hs]; simp only [Holds] at h; simp [h]

theorem eval_false_of_not_holds (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (hs : sortOf sig t = some .bool) (h : ¬ Holds m env t) : eval m t env = .ofBool false := by
  rw [eval_bool_of_sort m hEnv hs]; simp only [Holds, Bool.not_eq_true] at h; simp [h]

/-- A term of sort Int evaluates to an integer. -/
theorem eval_int_of_sort (m : Model sig) {env : Env m} (hEnv : env.Sorted) {t : Term}
    (h : sortOf sig t = some .int) : eval m t env = .ofInt (eval m t env).asInt := by
  obtain ⟨n, hn⟩ := (eval_sorted m hEnv t h).int_of
  simp [hn]

/-- Both sides of a well-sorted equation have one sort. -/
theorem sortOf_eq_inv {a b : Term} {s : Ty} (h : sortOf sig (.eq a b) = some s) :
    ∃ t, sortOf sig a = some t ∧ sortOf sig b = some t := by
  cases ha : sortOf sig a <;> cases hb : sortOf sig b <;>
    simp [sortOf_app, sortsOf_cons, sortsOf_nil, ha, hb, Head.resultSort] at h
  rename_i s1 s2
  exact ⟨s1, rfl, by rw [h.1]⟩

/-- An equation is Bool-sorted if it is sorted at all. -/
theorem sortOf_eq_bool {a b : Term} {s : Ty} (h : sortOf sig (.eq a b) = some s) : s = .bool := by
  cases ha : sortOf sig a <;> cases hb : sortOf sig b <;>
    simp [sortOf_app, sortsOf_cons, sortsOf_nil, ha, hb, Head.resultSort] at h
  exact h.2.symm

/-- A quantified formula is Bool-sorted if it is sorted at all. -/
theorem sortOf_quant_inv {q : Quantifier} {vs : List Var} {b : Term} {s : Ty}
    (h : sortOf sig (.quant q vs b) = some s) :
    s = .bool ∧ bindsWell sig vs = true ∧ sortOf sig b = some .bool := by
  rw [sortOf_quant] at h
  split at h
  · rename_i hc
    simp only [Option.some.injEq] at h
    exact ⟨h.symm, hc.1, hc.2⟩
  · simp at h

/-- Two terms of one sort, one of them Bool-sorted, have Bool values, so they are equal when
they hold together. -/
theorem value_eq_of_holds_iff (m : Model sig) {env : Env m} (hEnv : env.Sorted) {a b : Term}
    (ha : sortOf sig a = some .bool) (hb : sortOf sig b = some .bool)
    (h : Holds m env a ↔ Holds m env b) : eval m a env = eval m b env := by
  rw [eval_bool_of_sort m hEnv ha, eval_bool_of_sort m hEnv hb]
  simp only [Holds] at h
  cases h1 : (eval m a env).asBool <;> cases h2 : (eval m b env).asBool <;> simp_all

end Soundness

end Checker
