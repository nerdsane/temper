; A value read as one thing, and either way out needs it to be another: cvc5's proof finds a `false` under each `and`.
(declare-const held Int)
(declare-const other Int)
(declare-const open_now Bool)
(assert (= held 1))
(assert (or (and (= other 2) open_now (= held 2)) (and (= other 3) open_now (= held 3))))
