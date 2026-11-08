; It has a model, one whose sort S has a single value. Read at another sort, its fact would be false.
(declare-sort S 0)
(assert (forall ((x S) (y S)) (= x y)))
