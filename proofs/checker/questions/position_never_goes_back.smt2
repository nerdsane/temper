; A position on the control actor's log never goes back along an actor's log.
(declare-const position Int)
(declare-const sender_position Int)
(declare-const next_position Int)
(assert (>= next_position position))
(assert (or (= next_position position) (= next_position sender_position)))
(assert (>= sender_position position))
(assert (< next_position position))
