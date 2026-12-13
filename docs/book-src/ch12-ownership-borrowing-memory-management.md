# 12. Ownership, Borrowing & Memory Management

Krypt enforces Rust-inspired ownership and borrowing rules without requiring explicit lifetime parameters (`'a`) in v0.1.

### 1. Move Semantics vs. `Copy`

- **Copy types** (`i8`..`i64`, `u8`..`u64`, `f32`, `f64`, `bool`, `str`, `&T`) are copied implicitly on assignment or function calls.
- **Owned / Move types** (`String`, `&mut T`, `struct`, `enum`, and `Option`/`Result` containing non-Copy types) **transfer ownership** when assigned or passed by value:

```krypt
def consume(text: String):
    println("Consumed: {}", text)

def main():
    let s = String.from("hello")
    consume(s)
    # println("{}", s)  <-- COMPILE ERROR: use of moved value 's'
```

If you still need `s` afterward, either **borrow** it with `&s` or **clone** it with `s.clone()`:

```krypt
let s = String.from("hello")
let copy = s.clone()
consume(s)
println("Still owned: {}", copy)
```

If a `let mut` variable was moved, assigning a new value to it restores ownership.

### 2. Borrowing Rules (Aliasing XOR Mutability)

- **Shared Borrow (`&x`)**: Read-only access. Any number of `&x` borrows can exist simultaneously, but `x` cannot be mutated or moved while borrowed.
- **Mutable Borrow (`&mut x`)**: Exclusive read-write access. Requires `x` to be declared `let mut`. Only **one** `&mut x` can be active at a time, and no shared `&x` borrows or direct reads/writes to `x` are permitted while it is active.

```krypt
def increment(n: &mut i64):
    *n += 1

def main():
    let mut count = 10
    increment(&mut count)
    assert(count == 11, "count should be 11")
```

### 3. Branch-Aware Move Safety

If a variable is moved inside one branch of an `if` without being moved in all branches, the checker marks it as `MaybeMoved` afterward and prevents accidental use-after-move.

### 4. No Dangling References

Returning a reference (`&x` or `&mut x`) to a local variable from a function is rejected at compile time:

```krypt
def dangling() -> &i64:
    let x = 5
    return &x   # COMPILE ERROR: cannot return a reference to a local variable
```

### 5. Deterministic RAII Drop

At the end of every lexical block (or before `return`, `break`, or `continue`), Krypt automatically frees any still-owned heap values (`String`, or structs/enums containing `String`). Moved values are skipped automatically via compile-time-emitted ownership flags.
