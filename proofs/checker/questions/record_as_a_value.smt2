; A record value with typed fields. A move builds the next record from the old one's fields.
(declare-datatype Status ((opened) (closed)))
(declare-datatype Task ((task (status Status) (count Int) (limit Int))))
(declare-const current Task)
(assert (<= (count current) (limit current)))
(assert (< (count current) (limit current)))
(assert (not (<= (count (task (status current) (+ (count current) 1) (limit current))) (limit (task (status current) (+ (count current) 1) (limit current))))))
