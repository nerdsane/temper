; cvc5 and Z3 read this as "not every Boolean holds", which has a model. Reading the body as the constant would
; make it false, so one text would mean two things.
(assert (not (forall ((true Bool)) true)))
