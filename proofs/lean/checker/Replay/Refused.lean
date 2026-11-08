import Replay.CounterStaysInBound

/-!
# Broken proofs the checker refuses

SPEC S-VERIFY-03 wants edited steps, removed facts, cut-off proofs, wrong rule names and swapped
arguments all refused. These are a few of each, made from the real cvc5 proof of
`counter_stays_in_bound` and run by Lean's kernel. The gate's own corpus is the Rust checker's, and
it is not here.
-/

namespace Checker.Replay.CounterStaysInBound

/-- Replaces one line of a proof. -/
def withLine (i : Nat) (l : Line) : List Line := proof.set i l

/-- A proof cut short: its last line is gone, so it no longer ends in `false`. -/
example : accepts signature [] assertions .false_ proof.dropLast = false := by decide +kernel

/-- A fact removed from the question: the proof rests on an assumption the question doesn't give. -/
example : accepts signature [] assertions.tail .false_ proof = false := by decide +kernel

/-- The negated rule itself removed. -/
example : accepts signature [] assertions.dropLast .false_ proof = false := by decide +kernel

/-- The proof asked to show something other than what it shows. -/
example : accepts signature [] assertions .true_ proof = false := by decide +kernel

/-- An edited step: a line's rule swapped for another, the wrong name for what it does. -/
example : firstRefusedLine signature [] [] 0 (withLine 4 (.apply .contra [] [])) = some 4 := by
  decide +kernel

/-- An edited step: a constant in a line's argument changed, so a later line can't use it. -/
example : accepts signature [] assertions .false_ (withLine 4 (.apply .evaluate [] [.int 7])) = false := by
  decide +kernel

/-- Swapped arguments: `eq_resolve` given its two premises the wrong way round. -/
example : (proof.zipIdx.filterMap fun (l, i) =>
    match l with
    | .apply .eqResolve [a, b] [] =>
        if accepts signature [] assertions .false_ (proof.set i (.apply .eqResolve [b, a] [])) then
          some i else none
    | _ => none) = [] := by
  decide +kernel

/-- An assumption added out of nowhere: `false` assumed, then used as the proof's last line. -/
example : accepts signature [] assertions .false_ (proof ++ [.assume .false_]) = false := by
  decide +kernel

/-- A lemma nothing has refuted. -/
example : firstRefusedLine signature [] [] 0 [.lemma assertions] = some 0 := by decide +kernel

/-- The same lemma, once its refutation has been accepted, can be cited. -/
example : accepts signature [assertions] [] (.not (andOf assertions)) [.lemma assertions] = true := by
  decide +kernel

end Checker.Replay.CounterStaysInBound
