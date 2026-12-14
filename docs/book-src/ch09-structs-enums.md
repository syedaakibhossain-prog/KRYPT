# 9. Structs & Enums

### Structs (Product Types)

Define a `struct` to group related fields. Construct instances using **parentheses with named field arguments**: `StructName(field: val, ...)`:

```krypt
struct User:
    name: String
    age: i64
    active: bool

def birthday(u: &mut User):
    u.age += 1

def main():
    let mut alice = User(name: String.from("Alice"), age: 29, active: true)
    birthday(&mut alice)
    println("age = {}", alice.age)
```

> **Note:** Structs are **move types** by default. Pass `&User` when reading or `&mut User` when modifying fields so the caller keeps ownership. Accessing fields through `&User` or `&mut User` (`u.age`, `u.name.as_str()`) auto-dereferences cleanly without moving owned fields—moving a non-`Copy` field directly by value (`return u.name`) is rejected at compile time.

### Enums (Tagged Unions / Algebraic Data Types)

Enums let a value be one of several distinct variants, optionally carrying typed payload fields:

```krypt
enum Event:
    Start
    Resize(i64, i64)
    Message(String)

def main():
    let e1 = Event.Start
    let e2 = Resize(1920, 1080)          # Unqualified variant constructor
    let e3 = Event.Message(String.from("ready"))
```

Payload-free variants can be written as `Event.Start` (or unqualified inside `match`), and tuple variants can be constructed either as `Event.Resize(w, h)` or `Resize(w, h)`.
