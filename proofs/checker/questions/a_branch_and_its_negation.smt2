; (ite a b (not b)) is (= a b), and the other way round it is its negation.
(declare-const a Bool)
(declare-const b Bool)
(assert (ite a b (not b)))
(assert (ite a (not b) b))
