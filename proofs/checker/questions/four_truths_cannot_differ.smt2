; There are only two truth values. cvc5 says so by counting them, and the translation writes that out in rows.
(declare-const a Bool)
(declare-const b Bool)
(declare-const c Bool)
(declare-const d Bool)
(assert (distinct a b c d))
