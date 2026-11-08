; One record, one integer field. Rule: 0 <= n <= cap. Move: guard n < cap, next n = n + 1.
(declare-const n Int)
(declare-const cap Int)
(declare-const next_n Int)
(assert (and (<= 0 n) (<= n cap)))
(assert (< n cap))
(assert (= next_n (+ n 1)))
(assert (not (and (<= 0 next_n) (<= next_n cap))))
