;; Its initial memory is past what its bundle gives it, so it stops at instantiation (S-MODULE-09).
(component
    (core module $m
        (memory (export "memory") 32)
        (func (export "call") (param $input i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store (i32.const 8) (local.get $input))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))
