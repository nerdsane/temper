; A set field as a map to Bool. Rule: every member has a positive id. Move: add a member.
(declare-const members (Array Int Bool))
(declare-const added Int)
(assert (forall ((i Int)) (=> (select members i) (> i 0))))
(assert (> added 0))
(assert (not (forall ((i Int)) (=> (select (store members added true) i) (> i 0)))))
