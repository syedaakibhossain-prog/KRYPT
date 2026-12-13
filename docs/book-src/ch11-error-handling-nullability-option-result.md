# 11. Error Handling & Nullability (`Option` & `Result`)

Krypt has **no `null` pointer** and **no exceptions**. Use `Option[T]` for optional values and `Result[T, E]` for recoverable errors.

### `Option[T]`

```krypt
def safe_div(a: i64, b: i64) -> Option[i64]:
    if b == 0:
        return None
    return Some(a / b)

def main():
    match safe_div(42, 6):
        case Some(val):
            println("Result = {}", val)
        case None:
            println("Cannot divide by zero")
```

> When using `None` in a `let` binding, include a type annotation so the compiler knows `T`:
> `let empty: Option[i64] = None`

### `Result[T, E]`

```krypt
def parse_positive(n: i64) -> Result[i64, str]:
    if n <= 0:
        return Err("number must be positive")
    return Ok(n)

def main():
    match parse_positive(-5):
        case Ok(v):
            println("Valid: {}", v)
        case Err(msg):
            println("Error: {}", msg)
```
