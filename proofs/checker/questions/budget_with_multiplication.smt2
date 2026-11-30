; A constant multiple: three uses at two units each never pass the total when six are held.
(declare-const uses Int)
(declare-const total Int)
(assert (and (>= uses 0) (<= uses 3)))
(assert (= total 6))
(assert (> (* 2 uses) total))
