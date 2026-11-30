; Approved, or the value is the one wanted, and it is neither: cvc5's proof takes both out of the `or` in one step, by `chain_resolution`.
(declare-const held Int)
(declare-const wanted Int)
(declare-const approved Bool)
(assert (or approved (= held wanted)))
(assert (not approved))
(assert (not (= held wanted)))
