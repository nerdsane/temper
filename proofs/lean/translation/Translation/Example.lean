import Translation.Main

/-!
# A worked app: invoices and accounts

This shows the theorem is not empty. Each rule's questions are generated from the IR and proved
valid here by `simp` and `omega`, standing in for a solver, and the main theorem then gives the
rule on every run. Runs reach real states: moves commit, the number of records has no limit, a
fair run exists, and a waiting record does arrive on it.
-/

namespace Translation.Example

abbrev amount : Field := ⟨"amount", .int⟩
abbrev paid : Field := ⟨"paid", .int⟩
abbrev ceiling : Field := ⟨"ceiling", .int⟩

/-- A timer every new invoice arms: it expires the invoice, on its fire and on its give-up. -/
def expiryTimer : FollowOn where
  name := "expiry"
  action := "expire"
  giveUpAction := some "expire"
  target := .ownRecord
  dueAt := .plus (.read .context nowField) (.literal (86400000 : Int))
  input := []
  answeredOutside := false

def openInvoice : Action where
  name := "open"
  recordType := "Invoice"
  start := .firstMove
  guard := .and (.lessThan (.literal (0 : Int)) (.read .input amount))
    (.atMost (.read .input amount) (.literal (1000 : Int)))
  effects := [⟨statusField, .literal "Open"⟩, ⟨amount, .read .input amount⟩,
    ⟨paid, .literal (0 : Int)⟩]
  followOns := [expiryTimer]

def payInvoice : Action where
  name := "pay"
  recordType := "Invoice"
  start := .fromStatuses ["Open"]
  guard := .equal (.read .input amount) (.read .record amount)
  effects := [⟨statusField, .literal "Paid"⟩, ⟨paid, .read .record amount⟩]
  followOns := []

def expireInvoice : Action where
  name := "expire"
  recordType := "Invoice"
  start := .fromStatuses ["Open"]
  guard := .literal true
  effects := [⟨statusField, .literal "Expired"⟩]
  followOns := []

def createAccount : Action where
  name := "createAccount"
  recordType := "Account"
  start := .firstMove
  guard := .atMost (.literal (1000 : Int)) (.read .input ceiling)
  effects := [⟨statusField, .literal "Active"⟩, ⟨ceiling, .read .input ceiling⟩]
  followOns := []

def raiseCeiling : Action where
  name := "raiseCeiling"
  recordType := "Account"
  start := .fromStatuses ["Active"]
  guard := .atMost (.read .record ceiling) (.read .input ceiling)
  effects := [⟨ceiling, .read .input ceiling⟩]
  followOns := []

def billing : App := ⟨[openInvoice, payInvoice, expireInvoice, createAccount, raiseCeiling]⟩

theorem invoice_actions : actionsOn billing "Invoice" = [openInvoice, payInvoice, expireInvoice] := rfl
theorem account_actions : actionsOn billing "Account" = [createAccount, raiseCeiling] := rfl

/-- What a question about these actions says, in plain integers and strings, then solved. This
stands in for a solver: it is a proof, so it needs no trust in one. -/
macro "the_question_is_valid" "[" facts:Lean.Parser.Tactic.simpLemma,* "]" : tactic => `(tactic| (
  intro values
  simp [keepsFact, keepsPairOnLeft, keepsPairOnRight, keepsStepRule, staysWaitingOrArrives,
    cannotStartWaiting, endingArrives, waiting, factAbout, assumingBefore, moveAllowed,
    recordBefore, termsAfter, effectOn, moveReads, pairReads, beforeAndAfterReads, movedRecord,
    otherRecord, blankRecord, blankRow, blankValue, statusIsOneOf, nothingMore, Expr.toTerm,
    Term.eval, openInvoice, payInvoice, expireInvoice, createAccount, raiseCeiling, $facts,*]
  try grind))

/-! ## A single-record rule, with a helper fact -/

def paidIsNeverNegative : Expr OneRecord .bool := .atMost (.literal (0 : Int)) (.read .record paid)
def amountIsPositive : Expr OneRecord .bool := .lessThan (.literal (0 : Int)) (.read .record amount)

/-- Paying sets `paid` to `amount`, so the rule needs the helper fact that `amount` is positive. -/
def paidRule : Rule := .singleRecord "Invoice" paidIsNeverNegative amountIsPositive

theorem paid_rule_questions_are_valid :
    ∀ question ∈ singleRecordQuestions billing "Invoice" paidIsNeverNegative amountIsPositive,
      question.Valid := by
  simp only [singleRecordQuestions, invoice_actions, List.map_cons, List.map_nil, List.mem_cons,
    List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_⟩ <;> the_question_is_valid [paidIsNeverNegative, amountIsPositive]

/-- The main theorem, applied: no invoice on any run has a negative `paid`. -/
theorem paid_is_never_negative : paidRule.HoldsOnEveryRun billing :=
  valid_questions_mean_the_rule_holds billing paidRule _ rfl paid_rule_questions_are_valid

/-- With no helper fact the rule is just as true, but the question about paying is not valid: an
invoice with a negative `amount` is a value the question allows and no run reaches. So an invalid
question does not mean a false rule. This is "true but not yet proven" (S-VERIFY-03). -/
theorem without_its_helper_the_rule_has_an_invalid_question :
    ¬ (keepsFact (.and paidIsNeverNegative (.literal true)) payInvoice).Valid := by
  intro valid
  have answer := valid fun
    | .moved => fun field =>
      if same : field = paid then same ▸ (0 : Int)
      else if same : field = amount then same ▸ (-1 : Int)
      else if same : field = statusField then same ▸ "Open"
      else blankRow field
    | .input => fun field => if same : field = amount then same ▸ (-1 : Int) else blankRow field
    | .other => blankRow
    | .context => blankRow
  simp [keepsFact, factAbout, assumingBefore, moveAllowed, recordBefore, termsAfter, effectOn,
    moveReads, movedRecord, statusIsOneOf, Expr.toTerm, Term.eval, payInvoice, paidIsNeverNegative]
    at answer

/-! ## A step rule -/

def amountNeverChanges : Expr BeforeAndAfter .bool :=
  .equal (.read .before amount) (.read .after amount)

def amountRule : Rule := .stepRule "Invoice" amountNeverChanges

theorem amount_rule_questions_are_valid :
    ∀ question ∈ stepRuleQuestions billing "Invoice" amountNeverChanges, question.Valid := by
  have onExisting : (actionsOn billing "Invoice").filter (·.startsOnExisting) =
      [payInvoice, expireInvoice] := rfl
  simp only [stepRuleQuestions, onExisting, List.map_cons, List.map_nil, List.mem_cons,
    List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_⟩ <;> the_question_is_valid [amountNeverChanges]

/-- No move on an invoice changes its amount. -/
theorem amount_never_changes : amountRule.HoldsOnEveryRun billing :=
  valid_questions_mean_the_rule_holds billing amountRule _ rfl amount_rule_questions_are_valid

/-! ## A cross-record rule, over any number of invoices and accounts -/

def amountWithinCeiling : Expr TwoRecords .bool :=
  .atMost (.read .left amount) (.read .right ceiling)
def amountIsSmall : Expr OneRecord .bool := .atMost (.read .record amount) (.literal (1000 : Int))
def ceilingIsLarge : Expr OneRecord .bool := .atMost (.literal (1000 : Int)) (.read .record ceiling)

def ceilingRule : Rule :=
  .crossRecord "Invoice" "Account" amountWithinCeiling amountIsSmall ceilingIsLarge

theorem ceiling_rule_questions_are_valid :
    ∀ question ∈ crossRecordQuestions billing "Invoice" "Account" amountWithinCeiling
      amountIsSmall ceilingIsLarge, question.Valid := by
  simp only [crossRecordQuestions, singleRecordQuestions, invoice_actions, account_actions,
    List.map_cons, List.map_nil, List.cons_append, List.nil_append, List.mem_cons,
    List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;>
    the_question_is_valid [amountWithinCeiling, amountIsSmall, ceilingIsLarge]

/-- Every invoice's amount is within every account's ceiling, however many of each a run makes. -/
theorem every_amount_is_within_every_ceiling : ceilingRule.HoldsOnEveryRun billing :=
  valid_questions_mean_the_rule_holds billing ceilingRule _ rfl ceiling_rule_questions_are_valid

/-! ## A liveness rule, by the expiry timer -/

def isOpen : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Open")
def isSettled : Expr OneRecord .bool := .not isOpen
def expiryOutline : LeadsToOutline := ⟨"expiry", "expire", "expire"⟩

def settlesRule : Rule := .liveness "Invoice" isOpen isSettled (some expiryOutline)

theorem settles_rule_questions_are_valid :
    ∀ questions, questionsFor billing settlesRule = some questions →
      ∀ question ∈ questions, question.Valid := by
  intro questions translated
  have listed : questionsFor billing settlesRule = some
      [endingArrives isSettled isOpen expireInvoice, endingArrives isSettled isOpen expireInvoice,
        cannotStartWaiting isOpen isSettled payInvoice |> fun _ => staysWaitingOrArrives isOpen isSettled payInvoice,
        cannotStartWaiting isOpen isSettled payInvoice,
        staysWaitingOrArrives isOpen isSettled expireInvoice,
        cannotStartWaiting isOpen isSettled expireInvoice] := rfl
  rw [listed] at translated
  simp only [Option.some.injEq] at translated
  subst translated
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;> the_question_is_valid [isOpen, isSettled]

/-- Every open invoice settles on every fair run, whatever people do or do not do. -/
theorem every_open_invoice_settles : settlesRule.HoldsOnEveryRun billing :=
  valid_questions_mean_the_rule_holds billing settlesRule _ rfl
    (settles_rule_questions_are_valid _ rfl)

/-! ## None of this is empty: real runs -/

/-- An input or a context with one integer field set. -/
def rowWith (field : Field) (value : field.type.Value) : Row := fun other =>
  if same : field = other then same ▸ value else blankRow other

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

/-- From the point a run only idles, its world does not change. -/
theorem idling_changes_nothing {app : App} {run : Nat → Step} {start : Nat}
    (idles : ∀ later, start ≤ later → run later = .idle) (n : Nat) (atLeast : start ≤ n) :
    worldAt app run n = worldAt app run start := by
  induction atLeast with
  | refl => rfl
  | @step n atLeast ih =>
    simp only [worldAt, idles n atLeast, step, takeFollowOn, attemptOf]
    exact ih

/-- This run is fair, so the fairness predicate can be met and the liveness theorem is not empty. -/
theorem a_fair_run_exists : Fair billing openThenExpire := by
  have idles : ∀ later, 2 ≤ later → openThenExpire later = .idle := by
    intro later atLeast
    match later, atLeast with
    | n + 2, _ => rfl
  have nothingWaits : (worldAt billing openThenExpire 2).pending = [] := by decide
  intro n queued isQueued
  match n, isQueued with
  | 0, isQueued => simp [worldAt, World.empty] at isQueued
  | 1, isQueued =>
    have only : (worldAt billing openThenExpire 1).pending.length = 1 := by decide
    cases here : (worldAt billing openThenExpire 1).pending with
    | nil => simp [here] at only
    | cons first rest =>
      have noRest : rest = [] := by
        rw [here] at only
        simpa using only
      subst noRest
      rw [here] at isQueued
      have isFirst : queued = first := by simpa using isQueued
      subst isFirst
      refine ⟨1, Nat.le_refl 1, ?_⟩
      have atPosition : (worldAt billing openThenExpire 1).pending[0]? = some queued := by
        rw [here]
        rfl
      have due : isDue queued (rowWith nowField (86400000 : Int)) = true := by
        have isTheTimer : (worldAt billing openThenExpire 1).pending[0]?.map
            (isDue · (rowWith nowField (86400000 : Int))) = some true := by decide
        rw [atPosition] at isTheTimer
        simpa using isTheTimer
      exact ⟨atPosition, due⟩
  | n + 2, isQueued =>
    rw [idling_changes_nothing idles (n + 2) (by omega), nothingWaits] at isQueued
    simp at isQueued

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
        rw [writing_a_row_reads_back]
        rfl
      · rw [writing_a_row_leaves_the_others _ _ _ _ _ _ (fun both => same both.2)]
        exact madeSoFar id (by omega)
    · intro id atLeast
      rw [written, writing_a_row_leaves_the_others _ _ _ _ _ _ (fun both => by omega)]
      exact restNone id (by omega)

/-! ## A false rule: why two records matter -/

/-- "At most one invoice is open." Each invoice is its own actor, so nothing can make this true. -/
def atMostOneOpen : Expr TwoRecords .bool :=
  .not (.and (.equal (.read .left statusField) (.literal "Open"))
    (.equal (.read .right statusField) (.literal "Open")))

def atMostOneOpenRule : Rule :=
  .crossRecord "Invoice" "Invoice" atMostOneOpen (.literal true) (.literal true)

/-- Two invoices opened one after the other. -/
def openTwo : Nat → Step
  | 0 => .call "open" 0 (rowWith amount (5 : Int)) blankRow
  | 1 => .call "open" 1 (rowWith amount (5 : Int)) blankRow
  | _ => .idle

/-- The rule is false, with a run of two records, as the explorer would report (S-VERIFY-03). -/
theorem at_most_one_open_is_false : ¬ atMostOneOpenRule.HoldsOnEveryRun billing := by
  intro holds
  have first : (worldAt billing openTwo 2).records "Invoice" 0 =
      some (applyEffects openInvoice.effects
        (moveView blankRow (rowWith amount (5 : Int)) blankRow) blankRow) := rfl
  have second : (worldAt billing openTwo 2).records "Invoice" 1 =
      some (applyEffects openInvoice.effects
        (moveView blankRow (rowWith amount (5 : Int)) blankRow) blankRow) := rfl
  have answer := holds openTwo 2 0 1 _ _ first second (by simp)
  revert answer
  decide

/-- Its question about opening an invoice is rightly invalid: the other invoice may be open too. -/
theorem at_most_one_open_has_an_invalid_question :
    ¬ (keepsPairOnLeft atMostOneOpen (.literal true) openInvoice).Valid := by
  intro valid
  have answer := valid fun
    | .moved => blankRow
    | .other => rowWith statusField "Open"
    | .input => rowWith amount (5 : Int)
    | .context => blankRow
  revert answer
  decide

end Translation.Example
