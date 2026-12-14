# 12. Ownership, Borrowing & Memory Management

Understanding Chapter 12 is the key to mastering Krypt. Every compile-time memory safety check comes down to **three simple rules**:

1. **Every owned value has one owner.** Assigning or passing a non-`Copy` value moves ownership to the new binding, and the old binding can no longer be used.
2. **You can have either many immutable readers (`&T`) OR one mutable writer (`&mut T`), never both at the same time.**
3. **References cannot outlive the value they point to** (you cannot return `&local` from a function).

### 1. Move Semantics vs `Copy`

Primitive numbers, `bool`, `str`, `&T`, and raw pointers are **`Copy`**. Assigning `let y = x` copies the bits, leaving `x` valid.

Owned heap types (`String`, `Vec[T]`, `Box[T]`, `HashMap[K, V]`), `struct`s, `enum`s, and `&mut T` **Move** on assignment or by-value function call:

```krypt
# BROKEN: 's' is moved into 'consume', then used afterward
def consume(s: String):
    println("{}", s)

def bad():
    let s = String.from("hello")
    consume(s)
    # println("{}", s)  # ERROR: use of moved value 's'
```

There are **two ways to fix** this depending on what you want:

- **Option 1 — Borrow with `&s` (Zero copy, preferred):**
  ```krypt
  def inspect(s: &String):
      println("{}", s)

  def good_borrow():
      let s = String.from("hello")
      inspect(&s)       # Borrows s without moving it
      println("{}", s)  # Still valid!
  ```
- **Option 2 — Duplicate with `.clone()` (Independent copy):**
  ```krypt
  def good_clone():
      let s = String.from("hello")
      let copy = s.clone()
      consume(s)
      println("{}", copy)  # Independent owner, still valid!
  ```

If a `let mut` variable has been moved, assigning a brand-new value to it restores ownership:

```krypt
let mut name = String.from("first")
consume(name)
name = String.from("second")  # Ownership restored!
println("{}", name)
```

### 2. Borrowing: Shared (`&T`) vs Exclusive (`&mut T`)

Think of `&T` like a **read lock** and `&mut T` like an **exclusive write lock**:

- **Multiple `&T` allowed**: Any number of shared borrows can exist simultaneously while the owner is read-only.
- **Exclusive `&mut T`**: Requires `let mut`. Only one `&mut T` borrow can exist at a time, and you cannot read, write, move, or take `&T` on the owner while that `&mut` binding is alive.

```krypt
# BROKEN: conflicting &mut and & borrows active in the same scope
def bad_alias():
    let mut s = String.from("hi")
    let r1 = &s
    # let r2 = &mut s   # ERROR: cannot borrow 's' as mutable while borrowed
    println("{}", r1)
```

Scope-based borrowing resolves cleanly when borrows are in sequential scopes or temporary call arguments:

```krypt
def push_bang(s: &mut String):
    s.push_str("!")

def main():
    let mut s = String.from("Krypt")
    push_bang(&mut s)     # Temporary &mut borrow ends right after the call!
    println("{}", s)      # Safe to read again
    push_bang(&mut s)     # Safe to mutably borrow again
```

### 3. Borrowing & Mutating Struct Fields

When you hold a reference (`&User`, `&mut User`) or an owned struct, **calling methods on a non-`Copy` field** (such as `.as_str()`, `.len()`, `.clone()`) or passing **`&user.name`** borrows the field in place without moving it:

```krypt
struct User:
    name: String

impl User:
    def display(&self):
        println("{}", self.name.as_str())  # Borrowed read: does NOT move self.name

    def duplicate_name(&self) -> String:
        return self.name.clone()           # Clones out of &self without moving

    def shout(&mut self):
        self.name.push_str("!")            # Allowed because &mut self is mutable
```

Krypt enforces two strict rules on struct fields:

- **No moving non-`Copy` fields out by value**: Writing `return user.name` or `let s = user.name` fails with `cannot move non-Copy field 'name' out of struct 'User'`. Use `user.name.clone()` or borrow with `&user.name` / `.as_str()`.
- **Mutability propagates from the root**: Calling a mutable method like `user.name.push_str("!")` (or taking `&mut user.name`) is allowed only when `user` is `&mut User` or an unborrowed `let mut user`—attempting it through `user: &User` or an immutable `let user` is rejected at compile time.

### 4. Branch-Aware Move Checking (`MaybeMoved`)

If a value is moved inside only one arm of an `if`/`else`, Krypt tracks it as `MaybeMoved` after the `if` and refuses to read or move it again unless both branches leave it owned (or you reassign a `let mut` variable):

```krypt
let s = String.from("data")
if cond:
    consume(s)
# println("{}", s)  # ERROR: 's' may have been moved
```

### 5. No Dangling References

Returning a reference to a function-local variable is always rejected because the local stack frame disappears when the function returns:

```krypt
def bad_ref() -> &i64:
    let x = 42
    return &x   # ERROR: cannot return a reference to a local variable
```

Instead, return the owned value directly (`def good() -> i64: return 42`).

### 6. Deterministic RAII Drop

When any block exits (normally, or via `return`, `break`, `continue`, or `?`), Krypt emits `drop` calls in reverse declaration order for all still-owned variables (`String`, `Vec[T]`, `Box[T]`, `HashMap[K, V]`, and structs/enums containing them). Variables that were moved earlier are automatically skipped using compile-time ownership flags.
