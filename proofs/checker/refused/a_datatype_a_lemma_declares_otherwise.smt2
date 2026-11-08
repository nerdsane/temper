; It has a model: a status can be held. The lemma cited below declares Status with no such constructor, so what
; it says of every status says nothing of this one.
(declare-datatype Status ((opened) (closed (at Int)) (held)))
(declare-const status Status)
(assert (= status held))
