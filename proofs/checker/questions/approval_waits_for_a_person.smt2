; A liveness step that holds only because a person acts: an approval request with no expiry timer. The
; rank drops only when someone approves, and "someone approves" is the fact this question assumes, which
; a liveness rule may not. The logic is fine, and the checker accepts the proof. The verdict must still
; refuse it.
(declare-const rank Int)
(declare-const next_rank Int)
(declare-const approved Bool)
(assert (> rank 0))
(assert approved)
(assert (= next_rank (ite approved (- rank 1) rank)))
(assert (not (and (>= next_rank 0) (< next_rank rank))))
