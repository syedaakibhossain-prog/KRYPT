# 6. Operators & Type Casting

### Operator Precedence (Lowest to Highest)

| Precedence | Operators | Description |
|------------|-----------|-------------|
| 1 (lowest) | `or` | Short-circuiting logical OR |
| 2 | `and` | Short-circuiting logical AND |
| 3 | `==`, `!=`, `<`, `<=`, `>`, `>=` | Equality & ordering comparisons |
| 4 | `+`, `-` | Addition, subtraction |
| 5 | `*`, `/`, `%` | Multiplication, division, remainder |
| 6 | `as` | Explicit type conversion |
| 7 | `-x`, `not x`, `&x`, `&mut x`, `*x` | Unary negation, logical NOT, borrow, deref |
| 8 (highest) | `f(...)`, `a.b`, `a.m(...)`, `arr[i]`, `expr?` | Calls, fields, methods, indexing, `?` |

> **Python-style logic:** Use `and`, `or`, and `not` instead of `&&`, `||`, and `!`. Logical operators require `bool` operands.

Precedence controls grouping. If two function arguments have side effects that must happen in order, evaluate them in separate `let` statements before the call. The C backend does not guarantee left-to-right argument evaluation. Boolean `and` and `or` do short-circuit, so `count != 0 and total / count > 2` skips the division when `count` is zero.

### Explicit Type Casting (`as`)

Krypt **never** silently converts between numeric types (like `i32` -> `i64` or `i64` -> `f64`). Always make conversions explicit with `as`:

```krypt
def average(sum: i64, count: i64) -> f64:
    return (sum as f64) / (count as f64)

def main():
    let a: i32 = 25
    let b: i64 = a as i64
    let flag: i64 = true as i64  # bool -> integer (1 or 0)
    println("avg = {}, flag = {}", average(b, 4), flag)
```

### Compound Assignment

Mutable variables, struct fields, indexed `Vec` slots, and dereferenced `&mut` / `*mut` pointers support `=`, `+=`, `-=`, `*=`, and `/=`:

```krypt
let mut score = 10
score += 5
score *= 2
```
