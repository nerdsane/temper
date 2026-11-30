; The question each case in whole.txt runs on. It has no model, so a proof can reach `false`, which is the
; only place a proof left with a scope open, or one that stops short, can be told from one that is whole.
(declare-const p Bool)
(assert p)
(assert (not p))
