; It has a model, and it gives the rules over datatypes something to say.
(declare-datatype Pair ((mk (fst Int) (snd Int))))
(declare-datatype Door ((opened) (closed)))
(declare-datatype Slot ((held (by Int)) (lent (to Int))))
(declare-const p Bool)
(assert (or p p))
