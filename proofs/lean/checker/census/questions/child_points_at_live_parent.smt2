; Reference rule across two types. Move: delete a parent only if no live child names it.
(set-logic UF)
(declare-sort P 0) (declare-sort C 0)
(declare-fun live (P) Bool) (declare-fun alive (C) Bool) (declare-fun parent (C) P)
(declare-const gone P)
(assert (forall ((c C)) (=> (alive c) (live (parent c)))))
(assert (forall ((c C)) (=> (alive c) (not (= (parent c) gone)))))
(assert (not (forall ((c C)) (=> (alive c) (ite (= (parent c) gone) false (live (parent c)))))))
(check-sat)
