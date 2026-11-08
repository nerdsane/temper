; A record value with typed fields. A move builds the next record from the old one's fields.
(set-logic QF_DTLIA)
(declare-datatype Status ((open) (closed)))
(declare-datatype Task ((task (status Status) (count Int) (limit Int))))
(declare-const t Task)
(assert (<= (count t) (limit t)))
(assert (< (count t) (limit t)))
(assert (not (<= (count (task (status t) (+ (count t) 1) (limit t))) (limit (task (status t) (+ (count t) 1) (limit t))))))
(check-sat)
