# 12. Ownership, Borrowing & Memory Management

Use three rules to decide when a value can be read, changed or passed to another function.


1. **Every owned value has one owner.** Assigning or passing a non-`Copy` value moves ownership to the new binding, and the old binding can no longer be used.
2. **You can have either many immutable readers (`&T`) OR one mutable writer (`&mut T`), never both at the same time.**
3. **References cannot outlive the value they point to** (you cannot return `&local` from a function).

### 1. Move Semantics vs `Copy`

Numbers, `bool`, `str`, shared references, slices, raw pointers and `Var` handles are `Copy`. Assigning `let y = x` leaves `x` usable. Copying a view still borrows the same storage. `Option[T]` is `Copy` when `T` is `Copy`. `Result[T, E]` requires both payload types to be `Copy`.

Owned containers, `String`, `Tensor`, `Tape`, user-defined structs and enums, and `&mut T` move when assigned or passed by value.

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

### 4. Moves in branches and loops

A binding must be available on every path that reaches its next use. If one branch consumes a string and the other keeps it, a later read fails. A branch that returns immediately has no path to the later read.

A loop can reach the same call twice. In this example, the first iteration consumes `message`. The second iteration needs a fresh value. Assign the replacement before `continue` so every path back to the call restores ownership.

```krypt
def consume(message: String):
    println("{}", message)

def main():
    let mut message = String.from("first")
    for i in 0..2:
        consume(message)
        message = String.from("next")
        if i == 0:
            continue
    println("remaining = {}", message)
```

This prints `first`, `next` and `remaining = next`. Remove the assignment to reproduce the move error. If `consume` only needs to inspect the text, accept `&String` and call `consume(&message)` instead.

| Path | Ownership consequence |
|---|---|
| Fallthrough or `continue` | The next iteration sees the current move state. |
| `break` | A move before the break reaches code after the loop. |
| Zero iterations | A replacement inside the body alone cannot restore a value moved before the loop. |
| `return` or failed `?` | The function exits and drops its remaining owned values. |

### 5. Returning references

A function cannot return a reference to its local stack storage. For example, this fails to compile.

```krypt
def bad_ref() -> &i64:
    let x = 42
    return &x   # ERROR: cannot return a reference that may borrow a local variable
```

Instead, return the owned value directly (`def good() -> i64: return 42`).

A shared reference or slice passed by the caller can be forwarded through local aliases. A borrow of a local value still expires on return. For example, `let view = name.as_str()` cannot be returned when `name` is a local owned string. When the checker cannot establish a return origin, it may reject the program. Use an owned value for such results.

```krypt
def forward(x: &i64) -> &i64:
    let alias = x
    return alias
```

Borrowing a vector through `.at()` or `.as_slice()` keeps it borrowed in the binding's scope. Shadowing a reference does not release that scope's loan. This protects aliases that still refer to the original value.

A slice declared with `let view: &[i64] = &xs` keeps `xs` borrowed until the binding leaves scope. Use a nested block when you need to modify the vector afterward.

### 6. Deterministic RAII Drop

When any block exits (normally, or via `return`, `break`, `continue`, or `?`), Krypt emits `drop` calls in reverse declaration order for all still-owned variables (`String`, `Vec[T]`, `Box[T]`, `HashMap[K, V]`, and structs/enums containing them). Generated C uses live flags to skip bindings whose values have moved. An immediate process exit after a runtime panic can bypass normal scope cleanup.
