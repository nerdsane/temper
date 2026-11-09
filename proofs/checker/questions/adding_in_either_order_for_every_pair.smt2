; Some pair of values adds up differently in the other order: cvc5's proof takes the two `forall`s as one, by `quant-merge-prenex`.
(assert (not (forall ((v Int)) (forall ((w Int)) (= (+ v w) (+ w v))))))
