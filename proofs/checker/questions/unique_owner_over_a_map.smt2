; No two open records share an owner, the records held in a map from id to owner, the next state a store.
(declare-const is_open (Array Int Bool))
(declare-const owner (Array Int Int))
(declare-const moved Int)
(declare-const who Int)
(assert (forall ((a Int) (b Int)) (=> (and (not (= a b)) (select is_open a) (select is_open b)) (not (= (select owner a) (select owner b))))))
(assert (forall ((other Int)) (=> (select is_open other) (not (= (select owner other) who)))))
(assert (not (forall ((a Int) (b Int)) (=> (and (not (= a b)) (select (store is_open moved true) a) (select (store is_open moved true) b)) (not (= (select (store owner moved who) a) (select (store owner moved who) b)))))))
