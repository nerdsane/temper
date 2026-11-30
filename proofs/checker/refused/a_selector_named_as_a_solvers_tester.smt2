; A selector reads its field, and a solver's own function need not. To read is-d as this question's selector is to
; read false from (d false). Z3 reads it as its tester of d, which is true of (d false), so it finds a model.
(declare-datatype D ((d (is-d Bool))))
(assert (is-d (d false)))
