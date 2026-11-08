; No reserved word, and shaped like a rule. SMT-LIB reads |balance| as balance, so the binder hides the constant and
; the forall says every number is 5. To read them as two names is to prove that from balance being 5.
(declare-const balance Int)
(assert (= balance 5))
(assert (not (forall ((|balance| Int)) (= balance 5))))
