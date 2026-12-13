# 10. Pattern Matching (`match`)

`match` inspects a value (or a `&` reference to one) across ordered `case` arms:

```krypt
def describe_shape(s: &Shape):
    match s:
        case Circle(radius):
            println("Circle with radius {}", radius)
        case Rect(w, h):
            println("Rectangle {} x {}", w, h)
        case Dot:
            println("A single point")
```

### Supported Patterns

| Pattern | Example | Matches |
|---------|---------|---------|
| Variant destructuring | `case Circle(r):`, `case Some(v):`, `case Err(e):` | Enum / `Option` / `Result` variants with payload |
| Unit variant | `case Dot:`, `case None:` | Payload-free variants |
| Literal | `case 0:`, `case true:`, `case "quit":` | Integers, booleans, strings |
| Variable binding | `case other:` | Binds scrutinee to `other` |
| Wildcard | `case _:` | Matches anything without binding |

Matching on a variable **borrows** it rather than moving it, so the value remains usable after `match`.
