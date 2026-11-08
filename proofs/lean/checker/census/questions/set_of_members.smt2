; A set field as a map to Bool. Rule: every member has a positive id. Move: add a member.
(set-logic AUFLIA)
(declare-const m (Array Int Bool)) (declare-const x Int)
(assert (forall ((i Int)) (=> (select m i) (> i 0))))
(assert (> x 0))
(assert (not (forall ((i Int)) (=> (select (store m x true) i) (> i 0)))))
(check-sat)
