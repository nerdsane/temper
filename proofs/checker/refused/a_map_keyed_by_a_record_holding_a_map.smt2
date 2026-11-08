; cvc5 and Z3 read this one. It is refused with a map keyed by a map: a key holds no map, however deep.
(declare-datatype R ((r (m (Array Int Int)))))
(declare-datatype Q ((q (held R))))
(declare-const a (Array Q Int))
