; It holds on either side of a choice, and it doesn't hold: cvc5's proof resolves the two sides of the choice by `chain_resolution`.
(declare-const held Int)
(declare-const wanted Int)
(declare-const approved Bool)
(assert (or (and approved (> held wanted)) (and (not approved) (> held wanted))))
(assert (<= held wanted))
