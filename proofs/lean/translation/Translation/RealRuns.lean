import Translation.Billing
import Translation.Concrete

/-!
# None of this is empty: real runs

If no move ever committed, or no run were ever fair, every rule would hold of nothing and the main
theorem would say nothing. These theorems rule that out, and they do not depend on the theorem or on
any proof about rules, so a bug of that kind can't hide behind a proof that breaks first.
-/

namespace Translation.Example

/-- Open invoice 0 for 5, then deliver its timer once it is due, then nothing. -/
def openThenExpire : Nat → Step
  | 0 => .call "open" 0 (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))
  | 1 => .deliver 0 blankRow (rowWith nowField (86400000 : Int))
  | _ => .idle

/-- The step Lean computes commits: the invoice opens, its timer is armed, and it expires. -/
theorem the_invoice_opens_and_expires :
    ((worldAt billing openThenExpire 1).records "Invoice" 0).map (· statusField) = some "Open" ∧
    (worldAt billing openThenExpire 1).pending.length = 1 ∧
    ((worldAt billing openThenExpire 2).records "Invoice" 0).map (· statusField) = some "Expired" ∧
    (worldAt billing openThenExpire 2).pending.length = 0 := by
  decide

/-- This run is fair, so the fairness predicate can be met and the liveness theorem is not empty. -/
theorem a_fair_run_exists : Fair billing openThenExpire := by
  have idles : ∀ later, 2 ≤ later → openThenExpire later = .idle := by
    intro later atLeast
    match later, atLeast with
    | n + 2, _ => rfl
  refine fair_if_the_one_follow_on_ends idles (queued := arm
    (moveView blankRow (rowWith amount (5 : Int)) (rowWith nowField (0 : Int))) 0 expiryTimer)
    rfl ⟨rfl, ?_⟩ rfl
  decide

/-- A move on a new id commits, so a run can always make one more invoice. -/
def openInvoices : Nat → Step := fun id =>
  .call "open" id (rowWith amount (5 : Int)) blankRow

/-- There is no limit on the number of records a run makes: after `n` steps there are `n`. -/
theorem runs_make_any_number_of_records (n : Nat) :
    (∀ id, id < n → ((worldAt billing openInvoices n).records "Invoice" id).isSome = true) ∧
    (∀ id, n ≤ id → (worldAt billing openInvoices n).records "Invoice" id = none) := by
  induction n with
  | zero =>
    exact ⟨fun id below => absurd below (Nat.not_lt_zero id), fun id _ => rfl⟩
  | succ n ih =>
    obtain ⟨madeSoFar, restNone⟩ := ih
    have startsNew : allowedView (worldAt billing openInvoices n)
        ⟨openInvoice, n, rowWith amount (5 : Int), blankRow⟩ =
        some (moveView blankRow (rowWith amount (5 : Int)) blankRow) := by
      have isNone := restNone n (Nat.le_refl n)
      have openIsOnInvoices : openInvoice.recordType = "Invoice" := rfl
      simp only [allowedView, openIsOnInvoices, isNone]
      rfl
    have written : (worldAt billing openInvoices (n + 1)).records = putRow
        (worldAt billing openInvoices n).records "Invoice" n
        (applyEffects openInvoice.effects (moveView blankRow (rowWith amount (5 : Int)) blankRow)
          blankRow) := by
      simp only [worldAt]
      have attempted : attemptOf billing (worldAt billing openInvoices n) (openInvoices n) =
          some ⟨openInvoice, n, rowWith amount (5 : Int), blankRow⟩ := rfl
      simp only [step, attempted]
      have taken : takeFollowOn (worldAt billing openInvoices n) (openInvoices n) =
          worldAt billing openInvoices n := rfl
      simp only [taken, tryMove, startsNew]
      rfl
    constructor
    · intro id below
      rw [written]
      by_cases same : id = n
      · subst same
        simp [putRow]
      · simpa [putRow, same] using madeSoFar id (by omega)
    · intro id atLeast
      have notThisOne : id ≠ n := by omega
      rw [written]
      simpa [putRow, notThisOne] using restNone id (by omega)

end Translation.Example
