import Translation.Questions

/-!
# The worked app's definitions: invoices and accounts

`Example` proves rules of all four kinds about this app, and `RealRuns` shows runs of it do actual work.
-/

namespace Translation.Example

abbrev amount : Field := ⟨"amount", .int⟩
abbrev paid : Field := ⟨"paid", .int⟩
abbrev ceiling : Field := ⟨"ceiling", .int⟩

/-- A timer every new invoice arms: it expires the invoice when it fires, a day after the commit. As in
`temper-ir`, it names the action its fire runs and nothing else. -/
def expiryTimer : FollowOn where
  name := "expiry"
  kind := .timer "expire" (.literal (86400000 : Int))
  input := []

def openInvoice : Action where
  name := "open"
  recordType := "Invoice"
  start := .firstMove blankRow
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
  start := .firstMove blankRow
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

/-- An outside call every new charge makes. Its answer settles the charge, and each other outcome has its own
declared path, which leaves the charge lost. -/
def bankCall : FollowOn where
  name := "bank"
  kind := .call ⟨.text, .literal "charge"⟩ ⟨some "chargeDone", some "chargeLost", some "chargeLost", some "chargeLost"⟩
  input := []

def startCharge : Action where
  name := "startCharge"
  recordType := "Charge"
  start := .firstMove blankRow
  guard := .literal true
  effects := [⟨statusField, .literal "Asked"⟩]
  followOns := [bankCall]

def chargeDone : Action where
  name := "chargeDone"
  recordType := "Charge"
  start := .fromStatuses ["Asked"]
  guard := .literal true
  effects := [⟨statusField, .literal "Done"⟩]
  followOns := []

def chargeLost : Action := { chargeDone with
  name := "chargeLost"
  effects := [⟨statusField, .literal "Lost"⟩] }

def billing : App := ⟨[openInvoice, payInvoice, expireInvoice, createAccount, raiseCeiling, startCharge,
  chargeDone, chargeLost]⟩

theorem invoice_actions : actionsOn billing "Invoice" = [openInvoice, payInvoice, expireInvoice] := rfl
theorem account_actions : actionsOn billing "Account" = [createAccount, raiseCeiling] := rfl
theorem charge_actions : actionsOn billing "Charge" = [startCharge, chargeDone, chargeLost] := rfl

/-- An input or a context with one integer field set. -/
def rowWith (field : Field) (value : field.type.Value) : Row := fun other =>
  if same : field = other then same ▸ value else blankRow other

end Translation.Example
