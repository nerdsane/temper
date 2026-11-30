; It has a model: (r 1 2) holds, and (r x 2) does not for every x. Instantiating the first fact at 1 and 2
; replaces the outer x, and the inner binder's x stays its own.
(declare-fun r (Int Int) Bool)
(assert (forall ((x Int) (y Int)) (=> (r x y) (not (forall ((x Int)) (r x y))))))
(assert (r 1 2))
