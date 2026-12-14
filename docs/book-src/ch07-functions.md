# 7. Functions

Declare functions with `def`. Parameters require explicit types; return types follow `->` (omit `-> Type` when the function returns `()`).

```krypt
def square(n: i64) -> i64:
    return n * n

def greet(name: str):
    println("Hello, {}!", name)
```

### Recursion & Definition Order

Functions can be defined in any order inside a file and can call each other recursively. Krypt scans all top-level `struct`, `enum`, `trait`, `impl`, and `def` signatures before checking function bodies.

```krypt
def main():
    println("fib(8) = {}", fib(8))

def fib(n: i64) -> i64:
    if n <= 1:
        return n
    return fib(n - 1) + fib(n - 2)
```

### Mutable Parameters

Parameters are immutable bindings inside the function body unless prefixed with `mut`. Note that `mut x: i64` mutates the local copy inside the function—to mutate a caller's variable in place, pass `&mut T` (covered in Chapter 12).

```krypt
def clamp_non_neg(mut n: i64) -> i64:
    if n < 0:
        n = 0
    return n
```

### Return Path Checking

If a function declares `-> Type` (anything other than `()`), Krypt verifies that **every** control-flow path ends in a `return` (or diverges). Missing a return in an `else` branch produces a compile-time error.
