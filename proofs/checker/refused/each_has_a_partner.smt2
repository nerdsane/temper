; It has a model, and instantiating it carelessly would say more than it does.
(declare-datatype Two ((one) (two)))
(declare-fun g (Two Two) Bool)
(assert (forall ((x Two)) (exists ((y Two)) (g x y))))
(assert (not (exists ((y Two)) (g y y))))
