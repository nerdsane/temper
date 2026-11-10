;; A calling module that pages: it asks its one destination twice, a POST of "ask" to "ask" and then a GET of "again", and
;; answers the sum of what each reply says, as asks_once.wat reads one.
(component
    (type $destination' (variant (case "keeper")))
    (import "door-destination" (type $destination (eq $destination')))
    (type $method' (variant (case "get") (case "head") (case "post") (case "put") (case "patch") (case "delete")))
    (import "door-method" (type $method (eq $method')))
    (type $request' (record
        (field "destination" $destination)
        (field "method" $method)
        (field "path" string)
        (field "headers" (list (tuple string string)))
        (field "body" string)))
    (import "door-request" (type $request (eq $request')))
    (type $answer' (record (field "status" u64) (field "body" string)))
    (import "door-answer" (type $answer (eq $answer')))
    (type $reply' (variant (case "answered" $answer) (case "failed" u64) (case "refused") (case "unknown")))
    (import "door-reply" (type $reply (eq $reply')))
    (import "door-call" (func $door (param "request" $request) (result $reply)))
    (core module $memory
        (memory (export "memory") 1)
        (global $next (mut i32) (i32.const 1024))
        (func (export "realloc") (param i32 i32 i32 i32) (result i32)
            (local $at i32)
            (local.set $at
                (i32.and
                    (i32.add (global.get $next) (i32.sub (local.get 2) (i32.const 1)))
                    (i32.sub (i32.const 0) (local.get 2))))
            (global.set $next (i32.add (local.get $at) (local.get 3)))
            (local.get $at)))
    (core instance $mem (instantiate $memory))
    (core func $door_lowered
        (canon lower (func $door) (memory (core memory $mem "memory")) (realloc (core func $mem "realloc"))))
    (core module $m
        (import "mem" "memory" (memory 1))
        (import "door" "call" (func $door (param i32 i32 i32 i32 i32 i32 i32 i32 i32)))
        (data (i32.const 16) "ask")
        (data (i32.const 32) "ask")
        (data (i32.const 48) "again")
        ;; What the reply at this place says, as one number.
        (func $code (param $at i32) (result i64)
            (local $case i32)
            (local.set $case (i32.load8_u (local.get $at)))
            (if (result i64) (i32.eqz (local.get $case))
                (then
                    (i64.add
                        (i64.mul (i64.load (i32.add (local.get $at) (i32.const 8))) (i64.const 1000))
                        (i64.extend_i32_u (i32.load (i32.add (local.get $at) (i32.const 20))))))
                (else
                    (if (result i64) (i32.eq (local.get $case) (i32.const 1))
                        (then (i64.sub (i64.const -1000) (i64.load (i32.add (local.get $at) (i32.const 8)))))
                        (else (i64.sub (i64.const 0) (i64.extend_i32_u (local.get $case))))))))
        (func (export "call") (param $input i64) (result i32)
            ;; keeper, post, "ask", no headers, "ask", its reply at 64.
            (call $door (i32.const 0) (i32.const 2) (i32.const 16) (i32.const 3) (i32.const 0) (i32.const 0)
                (i32.const 32) (i32.const 3) (i32.const 64))
            ;; keeper, get, "again", no headers, no body, its reply at 96.
            (call $door (i32.const 0) (i32.const 0) (i32.const 48) (i32.const 5) (i32.const 0) (i32.const 0)
                (i32.const 0) (i32.const 0) (i32.const 96))
            (i32.store8 (i32.const 128) (i32.const 1))
            (i64.store (i32.const 136) (i64.add (call $code (i32.const 64)) (call $code (i32.const 96))))
            (i32.const 128)))
    (core instance $i
        (instantiate $m
            (with "mem" (instance $mem))
            (with "door" (instance (export "call" (func $door_lowered))))))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $mem "memory")))))
