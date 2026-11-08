; An exists in the rule: at least one owner remains after removing a different one.
(declare-sort User 0)
(declare-fun owner (User) Bool)
(declare-const gone User)
(declare-const keep User)
(assert (owner keep))
(assert (not (= keep gone)))
(assert (not (exists ((u User)) (ite (= u gone) false (owner u)))))
