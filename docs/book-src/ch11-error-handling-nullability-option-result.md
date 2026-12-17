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

### Propagating a failure and handling it at the call site

A list with 21 items and a page size of 10 needs three pages. An empty list needs zero pages. A page size of zero makes the request invalid. Returning `Result[i64, str]` keeps a valid count of zero distinct from an error.

Run [pages.kr](https://github.com/syedaakibhossain-prog/KRYPT/blob/main/examples/guide/pages.kr) with `kryptc run examples/guide/pages.kr` from the repository root.

```krypt
def positive(n: i64) -> Result[i64, str]:
    if n <= 0:
        return Err("page size must be positive")
    return Ok(n)

def page_count(items: i64, size: i64) -> Result[i64, str]:
    let width = positive(size)?
    if items < 0:
        return Err("item count cannot be negative")
    let full = items / width
    if items % width == 0:
        return Ok(full)
    return Ok(full + 1)

@test
def test_pages():
    assert(page_count(0, 10).unwrap_or(-1) == 0, "empty")
    assert(page_count(20, 10).unwrap_or(-1) == 2, "exact")
    assert(page_count(21, 10).unwrap_or(-1) == 3, "partial")
    assert(page_count(21, 0).is_err(), "zero width")
    assert(page_count(-1, 10).is_err(), "negative count")

def main():
    for size in [10, 0]:
        match page_count(21, size):
            case Ok(n):
                println("{} pages", n)
            case Err(msg):
                println("{}", msg)
```

Expected output

```text
3 pages
page size must be positive
```

For `size = 10`, the `?` extracts the value from `Ok(10)`. Integer division gives two full pages and the remainder adds one more. For `size = 0`, `positive` returns `Err`. The `?` returns that error from `page_count` before either division or remainder runs.

The caller chooses how to respond. Here `main` prints the error and continues. Run `kryptc test examples/guide/pages.kr` to check empty input, exact and partial pages, and two invalid requests. The tests use `-1` as a fallback because a successful page count can never be negative.
