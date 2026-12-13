# 6. Operators & Type Casting

### Precedence (Lowest to Highest)

1. Logical OR: `or`
2. Logical AND: `and`
3. Comparisons: `==`, `!=`, `<`, `<=`, `>`, `>=`
4. Addition / Subtraction: `+`, `-`
5. Multiplication / Division / Remainder: `*`, `/`, `%`
6. Type Cast: `as`
7. Unary: `-`, `not`, `&`, `&mut`, `*` (dereference)
8. Postfix: calls `f(...)`, field access `x.y`, method calls `x.m(...)`

> **Note:** Krypt uses `and`, `or`, `not` (like Python) instead of `&&`, `||`, `!`.

### Explicit Casting (`as`)

Krypt performs **no implicit numeric conversions**. Use `as` to convert between numeric types (or `bool` to numeric):

```krypt
def main():
    let a: i32 = 10
    let b: i64 = a as i64
    let f: f64 = (b as f64) / 4.0
    println("f = {}", f)
```

### Compound Assignment

Mutable bindings (and `&mut` dereferences) support `=`, `+=`, `-=`, `*=`, `/=`:

```krypt
let mut total = 100
total -= 25
total *= 2
```
