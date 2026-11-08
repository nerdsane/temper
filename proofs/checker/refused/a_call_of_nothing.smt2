; A constant with parentheses is no term of SMT-LIB's, and cvc5 and Z3 refuse it.
(declare-const x Int)
(assert (= (x) 1))
