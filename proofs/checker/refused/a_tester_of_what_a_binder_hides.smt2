; The binder hides the constructor. cvc5 refuses it.
(declare-datatype D ((c) (d)))
(assert (forall ((c D)) ((_ is c) c)))
