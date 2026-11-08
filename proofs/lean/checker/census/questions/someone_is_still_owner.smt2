; An exists in the rule: at least one owner remains after removing a different one.
(set-logic UF)
(declare-sort U 0)
(declare-fun owner (U) Bool)
(declare-const gone U) (declare-const keep U)
(assert (owner keep))
(assert (not (= keep gone)))
(assert (not (exists ((u U)) (ite (= u gone) false (owner u)))))
(check-sat)
