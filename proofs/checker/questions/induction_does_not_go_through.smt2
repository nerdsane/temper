; The rule is not preserved: nothing says the move's guard holds, so the solver finds a model. That says
; the proof does not go through, and only a run would say the rule is false.
(declare-const n Int)
(declare-const cap Int)
(declare-const next_n Int)
(assert (<= n cap))
(assert (= next_n (+ n 1)))
(assert (not (<= next_n cap)))
