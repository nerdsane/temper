; It has a model, and it gives a call something to get wrong.
(declare-fun f (Int) Int)
(declare-datatype Slot ((held (by Int)) (empty)))
(declare-const p Bool)
(assert (or p p))
