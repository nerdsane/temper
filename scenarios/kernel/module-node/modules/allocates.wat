;; It grows its memory without end, and only the memory limit stops it (S-MODULE-09).
(component
    (core module $m
        (memory (export "memory") 1)
        (func (export "call") (param $input i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store (i32.const 8) (block (result i64) (loop $again (drop (memory.grow (i32.const 1))) (br $again)) (unreachable)))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))
