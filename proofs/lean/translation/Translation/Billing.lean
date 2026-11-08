import Translation.Questions

/-!
# The worked app's definitions: invoices and accounts

`Example` proves rules of all four kinds about this app, and `RealRuns` shows runs of it do real work.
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

def billing : App := ⟨[openInvoice, payInvoice, expireInvoice, createAccount, raiseCeiling]⟩

theorem invoice_actions : actionsOn billing "Invoice" = [openInvoice, payInvoice, expireInvoice] := rfl
theorem account_actions : actionsOn billing "Account" = [createAccount, raiseCeiling] := rfl

/-- An input or a context with one integer field set. -/
def rowWith (field : Field) (value : field.type.Value) : Row := fun other =>
  if same : field = other then same ▸ value else blankRow other

end Translation.Example
