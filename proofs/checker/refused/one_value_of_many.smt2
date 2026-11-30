; It has a model: one value at 0 and not every value there.
(declare-fun f (Int) Int)
(assert (= (f 0) 0))
(assert (not (forall ((x Int)) (= (f x) 0))))
