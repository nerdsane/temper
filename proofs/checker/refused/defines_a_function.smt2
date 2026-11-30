; A fact states the whole of what it says, so a question has no definitions.
(declare-const n Int)
(define-fun more () Int (+ n 1))
(assert (> more 0))
