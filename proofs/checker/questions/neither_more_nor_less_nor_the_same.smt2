; Two numbers that differ, and neither is below or above the other: cvc5's proof takes the third of `=`, `<` and `>` from the first two.
(declare-const held Int)
(declare-const wanted Int)
(assert (not (= held wanted)))
(assert (>= held wanted))
(assert (<= held wanted))
