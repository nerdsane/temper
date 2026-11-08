; An agent's proof that only two truth values exist. It is a lemma about Bool, and over any sort with
; more values its words would be false, which is what a declaration the lemma can't share would make them.
(declare-const a Bool)
(declare-const b Bool)
(declare-const c Bool)
(assert (distinct a b c))
