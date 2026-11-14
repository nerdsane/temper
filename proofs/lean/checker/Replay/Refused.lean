import Replay.CounterStaysInBound

/-!
# Broken proofs the checker refuses

SPEC S-VERIFY-03 wants edited steps, removed facts, cut-off proofs, wrong rule names and swapped
arguments all refused. These are a few of each, made from cvc5's own proof of
`counter_stays_in_bound` and run by Lean's kernel. The proof check's own corpus is the Rust checker's, and its
hand-written refused proofs go through both, in `RefusedCorpus`.
-/

namespace Checker.Replay.CounterStaysInBound

/-- Replaces one command of a proof. -/
def withCommand (i : Nat) (c : Command) : List Command := commands.set i c

/-- A proof cut short: its last command is gone, so it no longer ends in `false`. -/
example : accepts signature [] facts commands.dropLast = false := by decide +kernel

/-- A fact removed from the question: the proof assumes what the question doesn't give. -/
example : accepts signature [] facts.tail commands = false := by decide +kernel

/-- The negated rule itself removed. -/
example : accepts signature [] facts.dropLast commands = false := by decide +kernel

/-- A step replaced by one that assumes what is no fact, at the last command. -/
example : accepts signature [] facts (withCommand (commands.length - 1) (.assume .false_)) = false := by
  decide +kernel

/-- An edited step: the last rule swapped for another, the wrong name for what it does. -/
example : accepts signature [] facts
    (withCommand (commands.length - 1) (.step .evaluate [] [.int 7] (some .false_))) = false := by
  decide +kernel

/-- A step's premises swapped: `eq_resolve` given its two premises the wrong way round. -/
example : (commands.zipIdx.filterMap fun (c, i) =>
    match c with
    | .step .eqResolve [a, b] [] _ =>
        if accepts signature [] facts (withCommand i (.step .eqResolve [b, a] [] none)) then
          some i else none
    | _ => none) = [] := by
  decide +kernel

/-- A question with a declared name it can't have read: free variables are for proofs. -/
example : accepts signature [] (facts ++ [.eq (.var ⟨"z", .int⟩) (.int 0)]) commands = false := by
  decide +kernel

/-- A lemma nothing has refuted. -/
example : firstRefused signature [] facts {} [.lemma [] 0 none] = some 0 := by decide +kernel

/-- The same lemma, once its refutation has been accepted, can be cited. -/
example : firstRefused signature [facts] facts {} [.lemma [] 0 none] = none := by decide +kernel

end Checker.Replay.CounterStaysInBound
