; A binder hides a function of its name, so this applies a number. cvc5 and Z3 refuse it.
(declare-fun f (Int) Int)
(assert (forall ((f Int)) (= (f 1) 1)))
