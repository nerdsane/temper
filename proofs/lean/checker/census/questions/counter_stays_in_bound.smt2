; Single record, one integer field. Rule: 0 <= n <= cap. Move: guard n < cap, n' = n + 1.
(set-logic QF_LIA)
(declare-const n Int) (declare-const cap Int) (declare-const n2 Int)
(assert (and (<= 0 n) (<= n cap)))
(assert (< n cap))
(assert (= n2 (+ n 1)))
(assert (not (and (<= 0 n2) (<= n2 cap))))
(check-sat)
