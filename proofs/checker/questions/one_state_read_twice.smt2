; Pure propositional and equality reasoning with an uninterpreted function: a state read twice is one state.
(declare-sort Actor 0)
(declare-fun epoch (Actor) Int)
(declare-const a Actor)
(declare-const b Actor)
(assert (= a b))
(assert (or (> (epoch a) (epoch b)) (< (epoch a) (epoch b))))
