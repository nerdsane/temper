; Two records, one owner each, and nothing stops a move from giving the second the first one's owner.
(declare-sort Task 0)
(declare-fun owner (Task) Int)
(declare-const moved Task)
(declare-const other Task)
(declare-const who Int)
(assert (not (= moved other)))
(assert (not (= (owner moved) (owner other))))
(assert (not (not (= who (owner other)))))
