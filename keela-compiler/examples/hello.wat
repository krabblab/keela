;; A program as the compiler will produce it: it works, talks to its host, and exits.
(module
  (import "keela" "print" (func $print (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "Hello from Keela.\n")

  (func $fibonacci (param $n i32) (result i32)
    (if (result i32) (i32.lt_u (local.get $n) (i32.const 2))
      (then (local.get $n))
      (else
        (i32.add
          (call $fibonacci (i32.sub (local.get $n) (i32.const 1)))
          (call $fibonacci (i32.sub (local.get $n) (i32.const 2)))))))

  ;; Exits with 0 only when the arithmetic is right.
  (func (export "main") (result i32)
    (call $print (i32.const 0) (i32.const 18))
    (i32.ne (call $fibonacci (i32.const 20)) (i32.const 6765))))
