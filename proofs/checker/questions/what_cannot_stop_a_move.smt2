; What the translation asks of a move with nothing that can stop it: the guard's "and nothing stops this" holds
; an `and` with `false` in it, which cvc5 reads away by `absorb`.
(declare-const amount Int)
(assert (not (=> (and (< 0 amount) (not (or (and (< 0 amount) false) false))) (< 0 amount))))
