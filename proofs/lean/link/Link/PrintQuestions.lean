import Link.Smt
import Translation.Example

/-! Prints the questions of the worked app's paid rule, for a solver: `lean --run` with the directory. -/

open Translation Translation.Example

def asked : List (String × Question) :=
  [("open", keepsFact (.and paidIsNeverNegative amountIsPositive) openInvoice),
   ("pay", keepsFact (.and paidIsNeverNegative amountIsPositive) payInvoice),
   ("expire", keepsFact (.and paidIsNeverNegative amountIsPositive) expireInvoice)]

def main (args : List String) : IO Unit := do
  let directory := args.headD "."
  for (name, q) in asked do
    IO.FS.writeFile s!"{directory}/{name}.smt2" (Link.questionText q)
