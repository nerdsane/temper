; Cross-record, any number of records, fields as functions, next state as ite on the record moved.
; Rule: no two open tasks have the same owner.
(set-logic UFLIA)
(declare-sort Task 0)
(declare-fun open (Task) Bool) (declare-fun owner (Task) Int)
(declare-const r Task) (declare-const who Int)
(assert (forall ((a Task) (b Task)) (=> (and (not (= a b)) (open a) (open b)) (not (= (owner a) (owner b))))))
(assert (forall ((o Task)) (=> (open o) (not (= (owner o) who)))))
(assert (not (forall ((a Task) (b Task)) (=> (and (not (= a b)) (ite (= a r) true (open a)) (ite (= b r) true (open b))) (not (= (ite (= a r) who (owner a)) (ite (= b r) who (owner b))))))))
(check-sat)
