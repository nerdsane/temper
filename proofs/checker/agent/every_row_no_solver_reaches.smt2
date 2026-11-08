; An agent's proof that also takes each computed rule the solver's proofs here don't, each on its own
; step, so that each is checked and Z3 is asked about each.
(declare-datatype Status ((opened) (closed (at Int))))
(declare-const p Bool)
(declare-const q Bool)
(declare-const n Int)
(declare-const s Status)
(assert (or p p))
(assert (not (or q p)))
(assert (< n 3))
(assert (> n 1))
