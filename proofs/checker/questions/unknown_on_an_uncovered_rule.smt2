; A rule across actors that nothing covers, and a solver that can't decide it. It says unknown, and the
; verdict says what would fix it.
(declare-fun rank (Int) Int)
(assert (forall ((x Int)) (> (rank x) (rank (+ x 1)))))
