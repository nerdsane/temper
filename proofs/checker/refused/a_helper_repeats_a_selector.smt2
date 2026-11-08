; A helper's question, with what looks like its own fact. A proof of false from the signature alone refutes
; whatever it asserts, so a rule that cites it holds whatever this says can't hold.
(declare-datatype Helper ((c (s Int) (s Int))))
(declare-const balance Int)
(assert (>= balance 0))
