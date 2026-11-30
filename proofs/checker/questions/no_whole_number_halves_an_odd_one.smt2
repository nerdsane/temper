; Twice a number is even, so it isn't one past twice another. cvc5 says so through a real number, which the
; translation writes in integers.
(declare-const x Int)
(declare-const y Int)
(assert (= (* 2 x) (+ (* 2 y) 1)))
