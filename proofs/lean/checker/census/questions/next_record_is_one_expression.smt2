; The next state is one expression over the move: if-then-else on the action.
; Rule: count >= 0 and (status = closed implies count = 0).
(set-logic QF_DTLIA)
(declare-datatype Status ((open) (closed)))
(declare-datatype Act ((inc) (dec) (close)))
(declare-const a Act) (declare-const s Status) (declare-const c Int)
(define-fun enabled () Bool (ite (= a inc) (= s open) (ite (= a dec) (and (= s open) (> c 0)) (= c 0))))
(define-fun c2 () Int (ite (= a inc) (+ c 1) (ite (= a dec) (- c 1) c)))
(define-fun s2 () Status (ite (= a close) closed s))
(assert (and (>= c 0) (=> (= s closed) (= c 0))))
(assert enabled)
(assert (not (and (>= c2 0) (=> (= s2 closed) (= c2 0)))))
(check-sat)
