; A sum with a payload. Rule: a held lease has a positive expiry.
(set-logic QF_DTLIA)
(declare-datatype Lease ((none) (held (until Int))))
(declare-const l Lease) (declare-const now Int) (declare-const ttl Int) (declare-const l2 Lease)
(assert (=> ((_ is held) l) (> (until l) 0)))
(assert (and (>= now 0) (> ttl 0)))
(assert (= l2 (ite ((_ is held) l) l (held (+ now ttl)))))
(assert (not (=> ((_ is held) l2) (> (until l2) 0))))
(check-sat)
