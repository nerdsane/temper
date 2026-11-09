;; A contract with two inputs: it answers their sum.
(component
    (core module $m
        (memory (export "memory") 1)
        (func (export "call") (param $first i64) (param $second i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store (i32.const 8) (i64.add (local.get $first) (local.get $second)))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (type $two (record (field "first" s64) (field "second" s64)))
    (export $input "two-inputs" (type $two))
    (func (export "call") (param "input" $input) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))
