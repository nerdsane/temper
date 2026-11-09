; Some pair of values is alike and isn't: the same with two `exists`.
(assert (exists ((v Int)) (exists ((w Int)) (and (= v w) (not (= v w))))))
