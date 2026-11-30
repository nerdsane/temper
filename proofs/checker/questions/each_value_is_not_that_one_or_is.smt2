; The same with the two the other way round: `bool-or-taut2`.
(declare-const held Int)
(declare-const open_now Bool)
(assert (not (forall ((v Int)) (or open_now (not (= held v)) (= v held)))))
