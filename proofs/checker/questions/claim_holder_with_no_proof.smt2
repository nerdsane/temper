; A unique key's claim covers this rule at run time, and nothing here proves it, so the solver finds a
; model. It is covered, and not yet proven.
(declare-sort Holder 0)
(declare-fun holds (Holder) Bool)
(declare-const first Holder)
(declare-const second Holder)
(assert (holds first))
(assert (holds second))
(assert (not (= first second)))
