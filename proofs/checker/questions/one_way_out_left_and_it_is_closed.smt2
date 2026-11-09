; A value read as one thing leaves one of two ways out, and that one is closed: cvc5's proof takes the `or` down to its one `and`.
(declare-const held Int)
(declare-const other Int)
(declare-const open_now Bool)
(assert (= held 1))
(assert (or (and (= other 2) open_now) (and (= other 3) open_now (= held 3))))
(assert (or (not open_now) (not (= other 2))))
