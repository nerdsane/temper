; Cross-record, any number of records, fields as functions, the next state an if-then-else on the record moved.
; Rule: no two open tasks have one owner.
(declare-sort Task 0)
(declare-fun is_open (Task) Bool)
(declare-fun owner (Task) Int)
(declare-const moved Task)
(declare-const who Int)
(assert (forall ((a Task) (b Task)) (=> (and (not (= a b)) (is_open a) (is_open b)) (not (= (owner a) (owner b))))))
(assert (forall ((other Task)) (=> (is_open other) (not (= (owner other) who)))))
(assert (not (forall ((a Task) (b Task)) (=> (and (not (= a b)) (ite (= a moved) true (is_open a)) (ite (= b moved) true (is_open b))) (not (= (ite (= a moved) who (owner a)) (ite (= b moved) who (owner b))))))))
