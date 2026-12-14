# 14. Compiler Diagnostics & Common Errors

`kryptc` reports the exact file, line, column, source underline, and (when helpful) a `help:` hint:

```text
error: use of moved value 's' (moved at line 7)
  --> examples/bad.kr:8:18
  |
8 |     println("{}", s)
  |                   ^
  help: borrow with '&s' or duplicate with 's.clone()'
```

### Troubleshooting Guide

| Error Message Pattern | Cause | How to Fix |
|-----------------------|-------|------------|
| `tabs are not allowed in indentation` | Mixed tab and space indentation | Replace tabs with 4 spaces (or configure your editor to insert spaces) |
| `type mismatch: expected 'i64', found 'i32'` | Implicit numeric widening is disallowed | Cast explicitly with `val as i64` |
| `cannot assign to immutable variable 'x'` | Reassigning or mutating a `let` variable | Declare `let mut x = ...` |
| `use of moved value 'x'` | Using a non-`Copy` variable after moving it | Borrow with `&x`, clone with `x.clone()`, or take `&T` in the callee |
| `cannot borrow 'x' as mutable because it is already borrowed` | Active `&x` and `&mut x` overlap | End or drop the shared borrow before taking `&mut x` |
| `cannot move non-Copy field 'f' out of struct 'S'` | Tried to move/copy a non-`Copy` field (`String`, `Vec`, `struct`) by value | Call `.clone()`, borrow `&s.f`, or call borrowing methods like `.as_str()` |
| `cannot mutate '...' through immutable reference` | Called a `&mut` method on a `&T` parameter or immutable variable | Accept `&mut T` or declare the owner with `let mut` |
| `function '...' must return '...' on all control-flow paths` | One `if`/`match` branch omits `return` | Ensure every path returns a matching value |
| `requires an 'unsafe:' block` | Dereferencing `*T`/`*mut T` or calling `extern "C"` | Wrap the low-level operation inside `unsafe:` |
