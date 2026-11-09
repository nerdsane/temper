; A constructor is injective, and a solver's own function need not be. To read is-c and abs as this question's
; constructors is to find both sides of the fact false, so a proof of false goes through. Z3 reads is-c as its tester
; of c, so (is-c d) and (is-c f) are both false and equal. cvc5 reads abs as the theory's, so (abs 1) and (abs (- 1))
; are both 1. Each finds a model.
(declare-datatype D ((c) (d) (f)))
(declare-datatype E ((is-c (x D))))
(declare-datatype G ((abs (a Int))))
(assert (or (= (is-c d) (is-c f)) (= (abs 1) (abs (- 1)))))
