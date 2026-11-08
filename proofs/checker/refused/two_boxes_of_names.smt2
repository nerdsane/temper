; It has a model, where a and b are one number, so these two boxes need not differ.
(declare-datatype Box ((box (content Int))))
(declare-const a Int)
(declare-const b Int)
(assert (= (box a) (box b)))
