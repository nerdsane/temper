; One selector over two fields, which cvc5 and Z3 refuse. It would read the first field for both, and two
; different values would be one value: the proof below is a proof of false from no facts.
(declare-datatype D ((c (s Int) (s Int))))
