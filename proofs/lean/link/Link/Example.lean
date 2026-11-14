import Link.Main

/-!
# The link is not empty

A question of the translation's kind, printed, refuted by a proof in the proof language, and so valid. It
says a value is what it is: small, and written by hand, so that it shows the link and not a solver.
`Billing` is the same for a rule of the worked app, with cvc5's proofs.
-/

namespace Link.Example

open Translation

abbrev amount : Field := ⟨"amount", .int⟩

/-- What a record's amount is, it is. -/
def sameAmount : Question := .eq (.var .moved amount) (.var .moved amount)

def printed : Checker.Term := .eq (.app (.symbol "moved.int.amount") []) (.app (.symbol "moved.int.amount") [])

def refutation : List Checker.Command :=
  [.assume (.not printed),
   .step .refl [] [.app (.symbol "moved.int.amount") []] (some printed),
   .step .contra [1, 0] [] (some .false_)]

theorem sameAmount_printed :
    printQuestion sameAmount = some (signatureOf (leaves sameAmount), printed) := by
  have hgood : namesAreGood (leaves sameAmount) = true := by decide +kernel
  have hprint : print sameAmount = printed := by decide +kernel
  simp [printQuestion, hgood, hprint]

theorem sameAmount_accepted :
    Checker.accepts (signatureOf (leaves sameAmount)) [] [.not printed] refutation = true := by
  decide +kernel

theorem sameAmount_valid : sameAmount.Valid :=
  accepted_proof_means_the_question_is_valid sameAmount_printed sameAmount_accepted

end Link.Example
