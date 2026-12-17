# 14. Compiler Diagnostics & Common Errors

Source diagnostics include a file, line, column and source span. The CLI counts lines and Unicode scalar values from one. Editors using `kryptc lsp` count lines and UTF-16 code units from zero. An emoji can occupy one CLI column and two editor units. For a lexical error (`K0100`), v1.0.0 highlights the complete unexpected character or escape, including an invalid escape such as `\λ`.

In a loop the move and its later use can point to the same line. For example, this call consumes `s` during the first iteration.

```krypt
def consume(s: String):
    println("{}", s)

def demonstrate_error():
    let s = String.from("owned")
    for i in 0..2:
        consume(s)
```

Running `kryptc check bad.kr` on that file produces the following diagnostic.

```text
error: use of moved value 's' (moved on a reachable path at line 7) [K0301]
  --> bad.kr:7:17
  |
7 |         consume(s)
  |                 ^
  help: borrow the value or reinitialize it before this use on every path, including later iterations
```

For read-only access, change the parameter to `s: &String` and pass `&s`. For a consuming function, create a new `String` on each iteration.

### Troubleshooting Guide

| Error Message Pattern | Cause | How to Fix |
|-----------------------|-------|------------|
| `standard module 'std.stats' is not imported` | Another file imported the package | Add `import std.stats` in the file containing the call |
| `cannot return a reference that may borrow a local variable` | A result might outlive the owner | Return the owned value or a view derived from a borrowed parameter |
| `cannot assign a capturing closure` | The destination may outlive the captured environment | Keep the closure in its original binding or pass a named function |
| `tabs are not allowed in indentation` | Mixed tab and space indentation | Replace tabs with 4 spaces (or configure your editor to insert spaces) |
| `type mismatch: expected 'i64', found 'i32'` | Implicit numeric widening is disallowed | Cast explicitly with `val as i64` |
| `cannot assign to immutable variable 'x'` | Reassigning or mutating a `let` variable | Declare `let mut x = ...` |
| `use of moved value 'x'` | Using a non-`Copy` variable after moving it | Borrow with `&x`, clone with `x.clone()`, or take `&T` in the callee |
| `cannot borrow 'x' as mutable because it is already borrowed` | Active `&x` and `&mut x` overlap | End the scope of the shared binding before taking `&mut x` |
| `cannot move non-Copy field 'f' out of struct 'S'` | Tried to move/copy a non-`Copy` field (`String`, `Vec`, `struct`) by value | Call `.clone()`, borrow `&s.f`, or call borrowing methods like `.as_str()` |
| `cannot mutate '...' through immutable reference` | Called a `&mut` method on a `&T` parameter or immutable variable | Accept `&mut T` or declare the owner with `let mut` |
| `function '...' must return '...' on all control-flow paths` | One `if`/`match` branch omits `return` | Ensure every path returns a matching value |
| `requires an 'unsafe:' block` | Dereferencing `*T`/`*mut T` or calling `extern "C"` | Wrap the low-level operation inside `unsafe:` |
