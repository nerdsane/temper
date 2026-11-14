import Translation.Main
import Translation.Concrete
import Translation.Billing

/-!
# A worked app: invoices and accounts

This shows the theorem is not empty. Each rule's questions are generated from the IR and proved
valid here by `simp` and `grind`, standing in for a solver, and the main theorem then gives the rule
on every run. `RealRuns` shows the runs of this app do actual work.
-/

namespace Translation.Example

/-- Standing in for a solver on this app's questions. -/
macro "the_answer_is_valid" "[" facts:Lean.Parser.Tactic.simpLemma,* "]" : tactic => `(tactic|
  the_question_is_valid [openInvoice, payInvoice, expireInvoice, createAccount, raiseCeiling,
    startCharge, chargeDone, chargeLost, $facts,*])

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
  refine ⟨?_, ?_, ?_⟩ <;> the_answer_is_valid [paidIsNeverNegative, amountIsPositive]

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
  simp [keepsFact, factAbout, assumingBefore, moveAllowed, moveGoesThrough, moveStops, effectsStopTerm,
    anyHolds, Expr.stopsTerm, recordBefore, termsAfter, effectOn, moveReads, movedRecord, statusIsOneOf,
    Expr.toTerm, Term.eval, payInvoice, paidIsNeverNegative]
    at answer

/-! ## A step rule -/

def amountNeverChanges : Expr BeforeAndAfter .bool :=
  .equal (.read .before amount) (.read .after amount)

/-- A first move has no amount before it to compare, so it answers `amountIsPositive` instead. -/
def amountRule : Rule := .stepRule "Invoice" amountNeverChanges amountIsPositive

theorem amount_rule_questions_are_valid :
    ∀ question ∈ stepRuleQuestions billing "Invoice" amountNeverChanges amountIsPositive,
      question.Valid := by
  simp only [stepRuleQuestions, invoice_actions, List.map_cons, List.map_nil, List.mem_cons,
    List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_⟩ <;> the_answer_is_valid [amountNeverChanges, amountIsPositive]

/-- An invoice starts with a positive amount, and no later move on it changes that amount. -/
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
    the_answer_is_valid [amountWithinCeiling, amountIsSmall, ceilingIsLarge]

/-- Every invoice's amount is within every account's ceiling, however many of each a run makes. -/
theorem every_amount_is_within_every_ceiling : ceilingRule.HoldsOnEveryRun billing :=
  valid_questions_mean_the_rule_holds billing ceilingRule _ rfl ceiling_rule_questions_are_valid

/-! ## A liveness rule, by an outside call with a path for each outcome -/

def isAsked : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Asked")
def isAnswered : Expr OneRecord .bool := .not isAsked
def bankOutline : LeadsToOutline := ⟨"bank", ["chargeDone", "chargeLost"]⟩

def answeredRule : Rule :=
  .liveness (.someRecord "Charge" isAsked) (.someRecord "Charge" isAnswered) (some bankOutline)

theorem answered_rule_questions_are_valid :
    ∀ questions, questionsFor billing answeredRule = some questions →
      ∀ question ∈ questions, question.Valid := by
  intro questions translated
  have listed : questionsFor billing answeredRule = some
      [endingArrives isAnswered isAsked chargeDone, endingArrives isAnswered isAsked chargeLost,
        staysWaitingOrArrives isAsked isAnswered chargeDone,
        cannotStartWaiting isAsked isAnswered chargeDone,
        staysWaitingOrArrives isAsked isAnswered chargeLost,
        cannotStartWaiting isAsked isAnswered chargeLost] := rfl
  rw [listed] at translated
  simp only [Option.some.injEq] at translated
  subst translated
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;> the_answer_is_valid [isAsked, isAnswered]

/-- A charge that is asked gets answered on every run on which everything queued ends, on each of the call's
four outcomes, whatever people do or do not do. A rule about follow-ons the IR can write, and the kernel's
own ends are all it leans on. -/
theorem every_charge_is_answered : answeredRule.HoldsOnEveryRun billing :=
  valid_questions_mean_the_rule_holds billing answeredRule _ rfl
    (answered_rule_questions_are_valid _ rfl)

/-! ## An arriving move that can stop -/

/-- The same charge, whose arriving move takes 100 from a count of milliseconds left. -/
abbrev left : Field := ⟨"left", .int⟩

def chargeSpends : Action := { chargeDone with
  effects := [⟨statusField, .literal "Done"⟩,
    ⟨left, .minusCount (.read .record left) (.literal (100 : Int))⟩] }

/-- A move that arrives must not stop. A count holding less than 100 makes this one stop, so the Rust step
refuses it, the record stays asked and the rule is false there. The question says so, and it gets no proof. -/
theorem an_arriving_move_that_can_stop_has_an_invalid_question :
    ¬ (endingArrives isAnswered isAsked chargeSpends).Valid := by
  intro valid
  have answer := valid fun
    | .moved => rowWith statusField "Asked"
    | .other => blankRow
    | .input => blankRow
    | .context => blankRow
  revert answer
  decide

/-- A question assumes the move goes through, so it asks nothing of a move that stops: the same move can't leave
a count below zero, and that needs no guard. -/
theorem a_move_that_goes_through_keeps_its_count :
    (keepsFact (.atMost (.literal (0 : Int)) (.read .record left)) chargeSpends).Valid := by
  the_answer_is_valid [chargeSpends]

/-- The same charge, whose arriving move makes a call whose request takes 100 from that count. Evaluating the
request stops the move as an effect would, so the question is just as invalid. -/
def chargeCallsOn : Action := { chargeDone with
  followOns := [⟨"receipt", .call ⟨.int, .minusCount (.read .record left) (.literal (100 : Int))⟩
    ⟨none, none, none, none⟩, []⟩] }

theorem an_arriving_move_whose_request_can_stop_has_an_invalid_question :
    ¬ (endingArrives isAnswered isAsked chargeCallsOn).Valid := by
  intro valid
  have answer := valid fun
    | .moved => rowWith statusField "Asked"
    | .other => blankRow
    | .input => blankRow
    | .context => blankRow
  revert answer
  decide

/-! ## A liveness rule by the expiry timer, and why a timer alone is not enough -/

def isOpen : Expr OneRecord .bool := .equal (.read .record statusField) (.literal "Open")
def isSettled : Expr OneRecord .bool := .not isOpen
def expiryOutline : LeadsToOutline := ⟨"expiry", ["expire"]⟩

def settlesRule : Rule :=
  .liveness (.someRecord "Invoice" isOpen) (.someRecord "Invoice" isSettled) (some expiryOutline)

theorem settles_rule_questions_are_valid :
    ∀ questions, questionsWhileNothingGivesUp billing settlesRule = some questions →
      ∀ question ∈ questions, question.Valid := by
  intro questions translated
  have listed : questionsWhileNothingGivesUp billing settlesRule = some
      [endingArrives isSettled isOpen expireInvoice,
        staysWaitingOrArrives isOpen isSettled payInvoice,
        cannotStartWaiting isOpen isSettled payInvoice,
        staysWaitingOrArrives isOpen isSettled expireInvoice,
        cannotStartWaiting isOpen isSettled expireInvoice] := rfl
  rw [listed] at translated
  simp only [Option.some.injEq] at translated
  subst translated
  simp only [List.mem_cons, List.not_mem_nil, or_false, forall_eq_or_imp, forall_eq]
  refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> the_answer_is_valid [isOpen, isSettled]

/-- Every open invoice settles on every run on which everything queued ends and nothing gives up, whatever
people do or do not do. An actual timer, with no action of its own for a give-up, gets this far. -/
theorem every_open_invoice_settles_while_nothing_gives_up :
    settlesRule.HoldsWhileNothingGivesUp billing :=
  delivery_questions_mean_the_rule_holds_while_nothing_gives_up billing settlesRule _ rfl
    (settles_rule_questions_are_valid _ rfl)

/-- The timer's give-up writes no record, and S-VERIFY-03 asks the rule to hold on that path too. So on the
full claim, the commit that arms the timer has to answer as a move that starts a record waiting with nothing
owed, and it can't. The question says so with an invoice that opens: nothing a solver could prove. -/
theorem the_timer_alone_has_an_invalid_question :
    ¬ (cannotStartWaiting isOpen isSettled openInvoice).Valid := by
  intro valid
  have answer := valid fun
    | .moved => blankRow
    | .other => blankRow
    | .input => rowWith amount (5 : Int)
    | .context => blankRow
  revert answer
  decide

/-- A person's move that arms the expiry timer again and leaves the invoice open: its question is not valid, and
moves like it make the rule false (`a_timer_armed_again_for_ever_leaves_the_rule_false`). -/
def renewInvoice : Action := { expireInvoice with name := "renew", effects := [], followOns := [expiryTimer] }

theorem a_move_that_arms_the_timer_again_has_an_invalid_question :
    ¬ (rearmingArrives isOpen isSettled renewInvoice).Valid := by
  intro valid
  have answer := valid fun
    | .moved => rowWith statusField "Open"
    | .other => blankRow
    | .input => blankRow
    | .context => blankRow
  revert answer
  decide

/-- A move that arms it again and settles the invoice leaves nothing waiting, and its question is valid. -/
theorem a_move_that_arrives_may_arm_the_timer_again :
    (rearmingArrives isOpen isSettled { expireInvoice with followOns := [expiryTimer] }).Valid := by
  the_answer_is_valid [isOpen, isSettled, expiryTimer]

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
