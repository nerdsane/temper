; Distinct, xor and a chain of equalities over an uninterpreted sort.
(declare-sort Slot 0)
(declare-const one Slot)
(declare-const two Slot)
(declare-const three Slot)
(assert (distinct one two three))
(assert (= one three))
