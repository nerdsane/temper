; A leads-to step: a due timer fires or its give-up is journaled, and on each path the rank drops
; and stays at or above zero until the work is done.
(declare-const rank Int)
(declare-const next_rank Int)
(declare-const fired Bool)
(declare-const gave_up Bool)
(assert (> rank 0))
(assert (or fired gave_up))
(assert (= next_rank (ite fired (- rank 1) 0)))
(assert (not (and (>= next_rank 0) (< next_rank rank))))
