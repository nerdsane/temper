; Every value is the held one or the held one isn't it, and something says one isn't: cvc5's proof calls the `or` true, by `bool-or-taut`.
(declare-const held Int)
(declare-const open_now Bool)
(assert (not (forall ((v Int)) (or open_now (= v held) (not (= held v))))))
