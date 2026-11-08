; cvc5 and Z3 refuse it: no value of D can ever be built, so it has no model, and the rules take for granted
; that a sort has a value.
(declare-datatype D ((c (f D))))
(assert (forall ((v D)) false))
