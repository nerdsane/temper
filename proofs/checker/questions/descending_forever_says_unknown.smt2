; A rule the solver can't decide: a function on the integers that always goes down. It says unknown, and
; an unknown never counts as proven.
(declare-fun rank (Int) Int)
(assert (forall ((x Int)) (> (rank x) (rank (+ x 1)))))
