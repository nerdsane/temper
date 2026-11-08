; A proof may write a tester this way, and a question can't: no solver reads it. cvc5 and Z3 refuse it.
(declare-datatype D ((c) (d)))
(declare-const x D)
(assert (is c x))
