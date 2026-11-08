; The next record is one expression over the move: an if-then-else on the action.
; Rule: count >= 0, and closed implies count = 0.
(declare-datatype Status ((opened) (closed)))
(declare-datatype Action ((increment) (decrement) (close)))
(declare-const action Action)
(declare-const status Status)
(declare-const count Int)
(assert (and (>= count 0) (=> (= status closed) (= count 0))))
(assert (ite (= action increment) (= status opened) (ite (= action decrement) (and (= status opened) (> count 0)) (= count 0))))
(assert (not (and (>= (ite (= action increment) (+ count 1) (ite (= action decrement) (- count 1) count)) 0) (=> (= (ite (= action close) closed status) closed) (= (ite (= action increment) (+ count 1) (ite (= action decrement) (- count 1) count)) 0)))))
