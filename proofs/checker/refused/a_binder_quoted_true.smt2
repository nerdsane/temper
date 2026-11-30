; The same text as a_binder_named_true, with the binder quoted. SMT-LIB reads |true| as true, so under this binder a
; solver reads the body as the variable. To read it as the constant is to accept a proof of what has a model: the
; binder here is false when the variable is.
(assert (not (forall ((|true| Bool)) true)))
