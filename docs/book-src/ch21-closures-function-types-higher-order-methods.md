# 21. Closures, Function Types & Higher-Order Methods

### First-Class Functions (`fn(...) -> ...`) & Closures (`|...| ...`)

Pass named functions (`def`) or inline anonymous closures (`|args| expr`) as values:

```krypt
def double(x: i64) -> i64:
    return x * 2

def apply(f: fn(i64) -> i64, val: i64) -> i64:
    return f(val)

def main():
    # Named function passed directly as fn(i64) -> i64
    assert(apply(double, 21) == 42, "named fn")

    # Inline closure capturing an outer variable
    let factor = 3
    let scale: fn(i64) -> i64 = |x: i64| x * factor
    println("scaled = {}", scale(7))
```

Closure parameter and return types can often be omitted when passed directly to `apply`, `.map()`, or `.filter()`.

### Capture Safety Rules

- Closures capture outer **`Copy`** variables (`i64`, `f64`, `bool`, `str`, `&T`) by value on the stack with **zero heap allocation**.
- Capturing non-`Copy` values (`String`, `Vec[T]`, `struct`) by move into a closure is disallowed at compile time (`cannot capture non-Copy variable`).
- A closure that captures locals cannot be returned. The checker also rejects assigning a capturing closure to storage that may outlive its environment. Keep the closure in a local binding or pass it directly to a higher-order function.

### Higher-Order Methods on `Vec[T]` & `&[T]`

| Method | Callback Type | Return Type | Description |
|--------|---------------|-------------|-------------|
| `.map(f)` | `fn(T) -> U` | `Vec[U]` | Transforms every element into a new `Vec[U]` |
| `.filter(pred)` | `fn(T) -> bool` | `Vec[T]` | Keeps elements where `pred` returns `true` |
| `.any(pred)` | `fn(T) -> bool` | `bool` | Returns `true` on the first element matching `pred` |
| `.all(pred)` | `fn(T) -> bool` | `bool` | Returns `true` if every element matches `pred` |
| `.for_each(f)` | `fn(T) -> ()` | `()` | Executes `f` once per element |

```krypt
def main():
    let nums = [1, 2, 3, 4, 5, 6]
    let offset = 10
    let result = nums
        .filter(|x| x % 2 == 0)
        .map(|x| x + offset)

    assert(result.len() == 3, "3 even elements")
    assert(result.any(|x| x == 14), "contains 14")
    assert(result.all(|x| x > 10), "all > 10")
    result.for_each(|x| println("{}", x))
```
