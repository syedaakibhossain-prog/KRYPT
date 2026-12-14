# 10. Pattern Matching (`match`)

`match` branches cleanly on enum variants, `Option[T]`, `Result[T, E]`, integers, booleans, and strings:

```krypt
enum Command:
    Quit
    Move(i64, i64)
    Echo(str)

def run_cmd(cmd: &Command):
    match cmd:
        case Quit:
            println("Shutting down")
        case Move(x, y):
            println("Moving to ({}, {})", x, y)
        case Echo(text):
            println("Echo: {}", text)
```

### Supported `case` Patterns

| Pattern Kind | Syntax Example | Matches |
|--------------|----------------|---------|
| Variant destructuring | `case Move(x, y):`, `case Some(v):`, `case Err(e):` | Variants carrying payloads |
| Unit variant | `case Quit:`, `case None:` | Payload-free variants |
| Literal | `case 0:`, `case true:`, `case "help":` | Exact integer, bool, or `str` values |
| Variable binding | `case code:` | Matches anything and binds value to `code` |
| Wildcard | `case _:` | Matches anything without binding |

### Key Behavior: `match` Borrows Variables

Matching on a variable **borrows** it rather than moving it, so non-`Copy` structs or enums remain valid after the `match` block (if payload bindings are copied or borrowed as references):

```krypt
let msg: Result[i64, str] = Ok(42)
match msg:
    case Ok(n):
        println("Got {}", n)
    case Err(e):
        println("Failed: {}", e)
```
