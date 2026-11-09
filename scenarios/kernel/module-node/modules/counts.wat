;; A static counter, a global and a sentinel: 42011 on a fresh instance, and anything else on one that kept its state
;; (S-MODULE-05).
(component
    (core module $m
        (memory (export "memory") 1)
        (global $count (mut i64) (i64.const 0))
        (data (i32.const 64) "\2a")
        (func $bump
            (i64.store (i32.const 72) (i64.add (i64.load (i32.const 72)) (i64.const 1)))
            (global.set $count (i64.add (global.get $count) (i64.const 1))))
        (func (export "call") (param $input i64) (result i32)
            (call $bump)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store
                (i32.const 8)
                (i64.add
                    (i64.add
                        (i64.mul (i64.load8_u (i32.const 64)) (i64.const 1000))
                        (i64.mul (i64.load (i32.const 72)) (i64.const 10)))
                    (global.get $count)))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))
