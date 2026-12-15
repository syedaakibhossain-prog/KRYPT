# 11. Error Handling & Nullability (`Option` & `Result`)

Krypt has **no `null` pointer** and **no exceptions**. Absence of a value and recoverable errors are modeled directly in the type system:

- **`Option[T]`**: Either `Some(value)` or `None`.
- **`Result[T, E]`**: Either `Ok(value)` or `Err(error)`.

### Using `Option[T]`

```krypt
def find_even(nums: &[i64]) -> Option[i64]:
    for n in nums:
        if n % 2 == 0:
            return Some(n)
    return None

def main():
    let data = [1, 3, 7, 8, 9]
    match find_even(&data):
        case Some(val):
            println("First even = {}", val)
        case None:
            println("No even number found")
```

> **Tip:** If you assign `None` directly to a variable without context, add a type annotation so Krypt knows `T`:
> `let mut cached: Option[i64] = None`

### Using `Result[T, E]`

```krypt
def parse_port(n: i64) -> Result[i64, str]:
    if n < 1 or n > 65535:
        return Err("port must be between 1 and 65535")
    return Ok(n)

def main():
    match parse_port(8080):
        case Ok(port):
            println("Listening on {}", port)
        case Err(msg):
            println("Invalid port: {}", msg)
```

> **Shortcut:** Inside functions returning `Result` or `Option`, use the postfix `?` operator (Chapter 20) instead of writing verbose `match` boilerplate for every step.

### Convenience Methods (`Option` & `Result`)

For quick branching or Copy fallbacks without a full `match`:

- On `Option[T]`: `.is_some() -> bool`, `.is_none() -> bool`, `.unwrap_or(default: T) -> T` (for `Copy` inner types)
- On `Result[T, E]`: `.is_ok() -> bool`, `.is_err() -> bool`, `.unwrap_or(default: T) -> T` (for `Copy` `Ok` types)
- String equality (`==` / `!=`) works directly across `str`, `String`, `&String`, and `&str`, and unit-only enums also compare directly with `==` / `!=`.
