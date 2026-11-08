; One selector in two constructors, one of them quoted. cvc5 and Z3 refuse it.
(declare-datatype D ((a (s Int)) (b (|s| Int))))
