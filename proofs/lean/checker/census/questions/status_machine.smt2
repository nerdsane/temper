; A payload-free sum as the status field. Rule: done implies finished >= created.
; Move: guard status = running, status' = done, finished' = now, now >= created.
(set-logic QF_DTLIA)
(declare-datatype Status ((open) (running) (done)))
(declare-const s Status) (declare-const s2 Status)
(declare-const created Int) (declare-const finished Int) (declare-const finished2 Int) (declare-const now Int)
(assert (=> (= s done) (>= finished created)))
(assert (= s running))
(assert (>= now created))
(assert (= s2 done))
(assert (= finished2 now))
(assert (not (=> (= s2 done) (>= finished2 created))))
(check-sat)
