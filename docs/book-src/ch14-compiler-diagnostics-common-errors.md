# 14. Compiler Diagnostics & Common Errors

`kryptc` prints source-annotated diagnostics showing the file, line, column, underlined source span, and a fix hint when applicable:

```text
error: use of moved value 's' (moved at line 7)
  --> examples/bad.kr:8:18
  |
8 |     println("{}", s)
  |                   ^
  help: borrow with '&s' or duplicate with 's.clone()'
```

Common error categories:
1. **Indentation errors**: Mixing tabs with spaces or dedenting to an unknown column.
2. **Type mismatches**: Passing `i32` where `i64` is expected (use `as` to cast explicitly).
3. **Immutability errors**: Assigning to a `let` variable or taking `&mut` on an immutable binding.
4. **Ownership / Borrow errors**: Use-after-move, mutating while shared-borrowed, or creating two active `&mut` references.
5. **Missing return path**: A function with `-> Type` that doesn't return on every branch.
