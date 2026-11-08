; A leads-to step: on each path the rank drops and stays above zero until it is done.
(set-logic QF_LIA)
(declare-const rank Int) (declare-const rank2 Int) (declare-const fired Bool) (declare-const gaveup Bool)
(assert (> rank 0))
(assert (or fired gaveup))
(assert (= rank2 (ite fired (- rank 1) 0)))
(assert (not (and (>= rank2 0) (< rank2 rank))))
(check-sat)
