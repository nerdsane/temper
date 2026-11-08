; An agent's proof that takes `evaluate` over each operator, each way it can come out, and
; `arith_poly_norm` over each arm of the normal form. None states its conclusion, so that what the code
; works out is what Z3 is asked about. `rows reached` counts rows, and this is for what they branch on.
(declare-const x Int)
(declare-const y Int)
(assert (>= x 1))
(assert (< x 1))
