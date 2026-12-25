; Every value is zero, or the switch is on, and it is off: cvc5 takes the switch out from under the `forall`, by `quant-miniscope-or`.
(declare-const on Bool)
(assert (forall ((v Int)) (or on (= v 0))))
(assert (not on))
